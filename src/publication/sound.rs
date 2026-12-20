//! Match the legacy custom TXXX, Xiph and iTunes freeform tags. Use the
//! concrete tag for each container so unrelated frames survive a round trip.
use anyhow::{Result, ensure};
use super::{info::Fields,metadata::get,artwork::Candidate};
use lofty::{
    aac::AacFile, config::{ParseOptions, WriteOptions}, flac::FlacFile, id3::v2::Id3v2Tag,
    iff::{aiff::AiffFile, wav::WavFile}, mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File},
    mpeg::MpegFile, ogg::{OpusFile, VorbisFile, tag::VorbisComments}, prelude::{AudioFile, TagExt},
};
use std::{fs::{self, File}, path::Path};

const KEY: &str = "BOOKMANAGER_RATING";

enum RatingTag {
    Id3(Id3v2Tag),
    Xiph(VorbisComments),
    Apple(Ilst),
}

fn apple() -> AtomIdent<'static> {
    AtomIdent::Freeform { mean: "com.bookmanager".into(), name: KEY.into() }
}

fn read(path: &Path, ext: &str) -> Result<RatingTag> {
    use RatingTag::*;
    let mut file = File::open(path)?;
    let opts = ParseOptions::new().read_properties(false);
    Ok(match ext {
        "aac" => Id3(AacFile::read_from(&mut file,opts)?.id3v2().cloned().unwrap_or_default()),
        "aiff"|"aif" => Id3(AiffFile::read_from(&mut file,opts)?.id3v2().cloned().unwrap_or_default()),
        "mp3" => Id3(MpegFile::read_from(&mut file,opts)?.id3v2().cloned().unwrap_or_default()),
        "wav"|"wave" => Id3(WavFile::read_from(&mut file,opts)?.id3v2().cloned().unwrap_or_default()),
        "flac" => {
            use lofty::ogg::OggPictureStorage;
            let flac=FlacFile::read_from(&mut file,opts)?;
            let mut comments=flac.vorbis_comments().cloned().unwrap_or_default();
            for (pic,info) in flac.pictures() {comments.insert_picture(pic.clone(),Some(*info))?;}
            Xiph(comments)
        }
        "m4a"|"m4b" => Apple(Mp4File::read_from(&mut file,opts)?.ilst().cloned().unwrap_or_default()),
        "oga"|"ogg"|"opus" => {
            let detected = lofty::probe::Probe::open(path)?.guess_file_type()?.file_type();
            if detected == Some(lofty::file::FileType::Opus) {
                Xiph(OpusFile::read_from(&mut file,opts)?.vorbis_comments().clone())
            } else {
                Xiph(VorbisFile::read_from(&mut file,opts)?.vorbis_comments().clone())
            }
        }
        _ => anyhow::bail!("평점을 기록할 수 없는 오디오 형식입니다."),
    })
}

pub fn rate(source: &Path, dest: &Path, ext: &str, score: u8) -> Result<()> {
    let score = score.to_string();
    let tag = read(source,ext)?;
    fs::copy(source, dest)?;
    let opts = WriteOptions::new();
    match tag {
        RatingTag::Id3(mut id3) => {
            id3.insert_user_text(KEY.to_owned(),score.clone());
            id3.save_to_path(dest,opts)?;
        }
        RatingTag::Xiph(mut comments) => {
            comments.insert(KEY.to_owned(),score.clone());
            comments.save_to_path(dest,opts)?;
        }
        RatingTag::Apple(mut ilst) => {
            ilst.replace_atom(Atom::new(apple(),AtomData::UTF8(score.clone())));
            ilst.save_to_path(dest,opts)?;
        }
    }
    let valid = match read(dest,ext)? {
        RatingTag::Id3(tag) => tag.get_user_text(KEY) == Some(score.as_str()),
        RatingTag::Xiph(tag) => tag.get(KEY) == Some(score.as_str()),
        RatingTag::Apple(tag) => tag.get(&apple()).is_some_and(|atom|atom.data().any(|field|
            matches!(field,AtomData::UTF8(text) if text == &score))),
    };
    ensure!(valid, "저장한 오디오 평점을 다시 확인하지 못했습니다.");
    Ok(())
}

fn update(tag:&mut lofty::tag::Tag,fields:&Fields,patch:&Fields)->Result<()> {
    use lofty::tag::{ItemKey as K,ItemValue,TagItem,TagType};
    for (key,item) in [("title",K::TrackTitle),("series",K::ContentGroup),("writer",K::TrackArtist),("album",K::AlbumTitle),
        ("album_artist",K::AlbumArtist),("composer",K::Composer),("year",K::RecordingDate),("summary",K::Comment),
        ("publisher",if tag.tag_type()==TagType::Mp4Ilst {K::Label} else {K::Publisher}),
        ("track_number",K::TrackNumber),("track_total",K::TrackTotal),("disc_number",K::DiscNumber),("disc_total",K::DiscTotal)] {
        let Some(text)=patch.get(key) else {continue;};
        let text=text.trim();
        if key=="publisher" {tag.remove_key(K::Label);tag.remove_key(K::Publisher);}
        if key=="summary" {
            tag.remove_key(K::Description);
            if !text.is_empty() && matches!(tag.tag_type(),TagType::Mp4Ilst|TagType::VorbisComments) {
                tag.insert_text(K::Description,text.into());
            }
        }
        tag.remove_key(item);
        if !text.is_empty() {
            if matches!(key,"track_number"|"track_total"|"disc_number"|"disc_total"|"year") {
                ensure!(text.parse::<u32>().is_ok(),"트랙 및 발행 연도는 0 이상의 정수로 입력하세요.");
            }
            ensure!(tag.insert_text(item,text.into()),"이 형식에 저장할 수 없는 오디오 항목입니다. {key}");
        }
    }
    if patch.contains_key("genre") || patch.contains_key("tags") {
        tag.remove_key(K::Genre);
        let mut seen=std::collections::HashSet::new();
        for v in ["genre","tags"].into_iter().flat_map(|k|get(fields,k).split([',',';','\n'])).map(str::trim) {
            if v.is_empty() || !seen.insert(v.to_lowercase()) {continue;}
            ensure!(tag.push(TagItem::new(K::Genre,ItemValue::Text(v.to_string()))),"장르를 기록할 수 없습니다.");
        }
    }
    Ok(())
}

pub fn write(path:&Path,dest:&Path,fields:&Fields,patch:&Fields,cover:Option<&Candidate>)->Result<()> {
    use lofty::tag::{SplitTag,MergeTag};
    let ext=super::extension(path);
    let tag=read(path,&ext)?;
    let replacement=cover.map(front_cover).transpose()?;
    let mut retained=Vec::new();
    fs::copy(path,dest)?;
    macro_rules! apply {
        ($value:expr)=>{{
            let (other,mut current)=$value.split_tag();
            update(&mut current,fields,patch)?;
            if let Some(pic)=&replacement {retained=install_cover(&mut current,pic,&ext);}
            other.merge_tag(current).save_to_path(dest,WriteOptions::new())?;
        }}
    }
    match tag {
        RatingTag::Id3(tag)=>apply!(tag),
        RatingTag::Xiph(tag)=>apply!(tag),
        RatingTag::Apple(tag)=>apply!(tag),
    }
    if let Some(pic)=&replacement {
        let images=pictures(dest)?;
        ensure!(images.first().is_some_and(|v|v.data()==pic.data()) && images.iter().skip(1).map(fingerprint).eq(retained),
            "저장한 오디오 표지 또는 다른 그림이 원본과 일치하지 않습니다.");
    }
    let mut actual=Fields::new();
    super::info::supplement(dest,&mut actual)?;
    for &k in patch.keys() {
        let expected=get(fields,k).trim();
        if matches!(k,"genre"|"tags") {continue;}
        let key=if k=="year" {"publish_date"} else {k};
        ensure!(get(&actual,key)==expected,"오디오 파일에 저장한 정보가 다릅니다. {k}");
    }
    Ok(())
}

use lofty::picture::{Picture,PictureType};

fn pictures(path:&Path)->Result<Vec<Picture>> {
    use lofty::prelude::TaggedFileExt;
    let audio=lofty::probe::Probe::open(path)?.guess_file_type()?
        .options(ParseOptions::new().read_properties(false)).read()?;
    Ok(audio.tags().iter().flat_map(|v|v.pictures().iter().cloned()).collect())
}

pub(super) fn original(path:&Path)->Result<Vec<u8>> {
    let pics=pictures(path)?;
    let chosen=pics.iter().min_by_key(|p|p.pic_type()!=PictureType::CoverFront)
        .ok_or_else(||anyhow::anyhow!("내장된 표지를 찾을 수 없습니다."))?;
    ensure!(chosen.data().len() as u64<=super::artwork::LIMIT,"내장 표지 용량이 큽니다.");
    Ok(chosen.data().to_owned())
}

fn front_cover(cover:&Candidate)->Result<Picture> {
    let format=if cover.format()==image::ImageFormat::Png {image::ImageFormat::Png} else {image::ImageFormat::Jpeg};
    let bytes=cover.render(format)?;
    ensure!(bytes.len()<=16<<20,"오디오 표지는 16 MiB 이하여야 합니다.");
    let mut picture=Picture::from_reader(&mut std::io::Cursor::new(bytes))?;
    picture.set_pic_type(PictureType::CoverFront);
    Ok(picture)
}

fn fingerprint(p:&Picture)->[u8;32] {
    use sha2::Digest;
    sha2::Sha256::digest(p.data()).into()
}

fn install_cover(current:&mut lofty::tag::Tag,front:&Picture,ext:&str)->Vec<[u8;32]> {
    let replace=current.pictures().iter().position(|p|p.pic_type()==PictureType::CoverFront)
        .or_else(||matches!(ext,"m4a"|"m4b").then_some(0));
    let mut others=Vec::new();
    for i in 0..current.pictures().len() {
        let picture=current.remove_picture(0);
        if Some(i)!=replace {others.push(picture);}
    }
    let retained=others.iter().map(fingerprint).collect();
    current.push_picture(front.clone());
    for p in others {current.push_picture(p);}
    retained
}
