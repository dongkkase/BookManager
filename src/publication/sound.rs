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

mod ogg_flac;

const KEY: &str = "BOOKMANAGER_RATING";

enum RatingTag {
    Id3(Id3v2Tag),
    Xiph(VorbisComments),
    Apple(Ilst),
}

fn apple() -> AtomIdent<'static> {
    AtomIdent::Freeform { mean: "com.bookmanager".into(), name: KEY.into() }
}

fn score(fields: &mut Fields, text: Option<&str>) {
    if let Some(value) = text.and_then(|s| s.trim().parse::<f64>().ok()).filter(|n| (0.0..=10.).contains(n)) {
        super::info::set(fields, "rating", &value.to_string());
    }
}

// The byte count in an MP3 Info frame can include that frame itself. It
// may use a higher rate to fit the index. Only override the average for
// explicit CBR streams with two matching, consecutive audio headers.
fn mp3_cbr(input: &mut (impl std::io::Read + std::io::Seek), hz: u32) -> Option<u32> {
    use std::io::{Read, SeekFrom};
    let mut first = [0; 40];
    input.rewind().ok()?;
    input.read_exact(&mut first).ok()?;
    if first.starts_with(b"ID3") {
        if first[6..10].iter().any(|&n| n > 127) { return None; }
        let size = first[6..10].iter().fold(0u64, |n, &b| (n << 7) + u64::from(b));
        let start = size + if first[3] == 4 && first[5] & 0x10 != 0 { 20 } else { 10 };
        input.seek(SeekFrom::Start(start)).ok()?;
        input.read_exact(&mut first).ok()?;
    }
    if hz == 0 || first[0] != 0xff || first[2] & 12 == 12 { return None; }
    let mono = first[3] >> 6 == 3;
    let (scale, side, rates) = match first[1] & 0xfe {
        0xfa => (144, if mono { 17 } else { 32 }, [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]),
        0xf2 | 0xe2 => (72, if mono { 9 } else { 17 }, [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0]),
        _ => return None,
    };
    if &first[4 + side..8 + side] != b"Info" { return None; }
    // Two Layer III frames fit in 3 KiB, including padding.
    let mut bytes = Vec::with_capacity(3072);
    bytes.extend_from_slice(&first);
    input.take(3072 - first.len() as u64).read_to_end(&mut bytes).ok()?;
    let mut offset = 0;
    let mut next = |header: u8| {
        let rate: u32 = rates[usize::from(header >> 4)] * 1000;
        if rate == 0 { return None; }
        offset += (scale * rate / hz + u32::from((header >> 1) & 1)) as usize;
        let frame = bytes.get(offset..offset + 4)?;
        (frame[..2] == first[..2] && frame[2] & 12 == first[2] & 12).then_some(frame[2])
    };
    let a = next(first[2])?;
    let b = next(a)?;
    (a >> 4 == b >> 4).then(|| rates[usize::from(a >> 4)] * 1000)
}

// Read the native tag before Lofty converts it into a generic TaggedFile.
// That conversion can discard TXXX, freeform atoms and private Xiph keys.
pub(super) fn inspect(path: &Path, fields: &mut Fields) -> Result<lofty::file::TaggedFile> {
    use lofty::{file::FileType, iff::{aiff::AiffCompressionType, wav::WavFormat}, mpeg::MpegVersion};
    use super::info::set;
    if ogg_flac::matches(path)? {
        let file = ogg_flac::read(path, false)?;
        set(fields, "container", "Ogg");
        set(fields, "codec", "FLAC");
        score(fields, file.vorbis_comments().and_then(|tag| tag.get(KEY)));
        return Ok(file.into());
    }
    let probe = lofty::probe::Probe::open(path)?.guess_file_type()?;
    let options = ParseOptions::new().read_cover_art(false);
    let Some(kind) = probe.file_type() else { return Ok(probe.options(options).read()?); };
    let mut source = probe.into_inner();
    let file = match kind {
        FileType::Mpeg => {
            let audio = MpegFile::read_from(&mut source, options)?;
            let props = audio.properties();
            let version = match props.version() {
                MpegVersion::V1 => "1", MpegVersion::V2 => "2", MpegVersion::V2_5 => "2.5", MpegVersion::V4 => "4",
            };
            set(fields, "codec", &format!("MPEG {version} Layer {}", *props.layer() as u8));
            if let Some(bps) = mp3_cbr(&mut source, props.sample_rate()) {
                set(fields, "bitrate", &bps.to_string());
            }
            score(fields, audio.id3v2().and_then(|t| t.get_user_text(KEY)));
            audio.into()
        }
        FileType::Aac => {
            let audio = AacFile::read_from(&mut source, options)?;
            set(fields, "codec", "AAC");
            score(fields, audio.id3v2().and_then(|t| t.get_user_text(KEY)));
            audio.into()
        }
        FileType::Wav => {
            let audio = WavFile::read_from(&mut source, options)?;
            let props = audio.properties();
            set(fields, "codec", &format!("{:?}", props.format()));
            if matches!(props.format(), WavFormat::PCM | WavFormat::IEEE_FLOAT) {
                pcm_rate(fields, props.sample_rate(), props.channels().into(), props.bit_depth().into());
            }
            score(fields, audio.id3v2().and_then(|t| t.get_user_text(KEY)));
            audio.into()
        }
        FileType::Aiff => {
            let audio = AiffFile::read_from(&mut source, options)?;
            let props = audio.properties();
            match props.compression_type() {
                None | Some(AiffCompressionType::None | AiffCompressionType::sowt) => {
                    set(fields, "codec", "PCM");
                    pcm_rate(fields, props.sample_rate(), props.channels(), props.sample_size());
                }
                Some(codec) => set(fields, "codec", &format!("{codec:?}")),
            }
            score(fields, audio.id3v2().and_then(|t| t.get_user_text(KEY)));
            audio.into()
        }
        FileType::Flac => {
            let audio = FlacFile::read_from(&mut source, options)?;
            set(fields, "codec", "FLAC");
            score(fields, audio.vorbis_comments().and_then(|t| t.get(KEY)));
            audio.into()
        }
        FileType::Opus => {
            let audio = OpusFile::read_from(&mut source, options)?;
            set(fields, "codec", "Opus");
            score(fields, audio.vorbis_comments().get(KEY));
            audio.into()
        }
        FileType::Vorbis => {
            let audio = VorbisFile::read_from(&mut source, options)?;
            set(fields, "codec", "Vorbis I");
            score(fields, audio.vorbis_comments().get(KEY));
            audio.into()
        }
        FileType::Mp4 => {
            let audio = Mp4File::read_from(&mut source, options)?;
            if let Some(codec) = audio.properties().codec() {
                set(fields, "codec", &format!("MPEG-4/{codec:?}"));
            }
            let rating = audio.ilst().and_then(|t| t.get(&apple())).and_then(|atom| atom.data().find_map(|data| match data {
                AtomData::UTF8(text) | AtomData::UTF16(text) => Some(text.as_str()),
                _ => None,
            }));
            score(fields, rating);
            audio.into()
        }
        _ => lofty::probe::Probe::with_file_type(source, kind).options(options).read()?,
    };
    Ok(file)
}

fn pcm_rate(fields: &mut Fields, rate: u32, channels: u16, bits: u16) {
    let bps = u64::from(rate) * u64::from(channels) * u64::from(bits);
    if bps > 0 { super::info::set(fields, "bitrate", &bps.to_string()); }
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
        "flac" | "ogg" | "oga" if ext == "flac" || ogg_flac::matches(path)? => {
            use lofty::ogg::OggPictureStorage;
            let flac = if ext == "flac" { FlacFile::read_from(&mut file,opts)? } else { ogg_flac::read(path, true)? };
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

fn save(source: &Path, dest: &Path, tag: RatingTag) -> Result<()> {
    if ogg_flac::matches(source)? && let RatingTag::Xiph(comments) = tag {
        return ogg_flac::write(source, dest, comments);
    }
    fs::copy(source, dest)?;
    let opts = WriteOptions::new();
    match tag {
        RatingTag::Id3(tag) => tag.save_to_path(dest, opts)?,
        RatingTag::Xiph(tag) => tag.save_to_path(dest, opts)?,
        RatingTag::Apple(tag) => tag.save_to_path(dest, opts)?,
    }
    Ok(())
}

pub fn rate(source: &Path, dest: &Path, ext: &str, score: u8) -> Result<()> {
    let score = score.to_string();
    let mut tag = read(source,ext)?;
    match &mut tag {
        RatingTag::Id3(id3) => {
            id3.insert_user_text(KEY.to_owned(),score.clone());
        }
        RatingTag::Xiph(comments) => {
            comments.insert(KEY.to_owned(),score.clone());
        }
        RatingTag::Apple(ilst) => {
            ilst.replace_atom(Atom::new(apple(),AtomData::UTF8(score.clone())));
        }
    }
    save(source, dest, tag)?;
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
    macro_rules! apply {
        ($value:expr)=>{{
            let (other,mut current)=$value.split_tag();
            update(&mut current,fields,patch)?;
            if let Some(pic)=&replacement {retained=install_cover(&mut current,pic,&ext);}
            other.merge_tag(current)
        }}
    }
    let updated = match tag {
        RatingTag::Id3(tag) => RatingTag::Id3(apply!(tag)),
        RatingTag::Xiph(tag) => RatingTag::Xiph(apply!(tag)),
        RatingTag::Apple(tag) => RatingTag::Apple(apply!(tag)),
    };
    save(path, dest, updated)?;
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
    if ogg_flac::matches(path)? {
        use lofty::ogg::OggPictureStorage;
        return Ok(ogg_flac::read(path, true)?.pictures().iter().map(|p| p.0.clone()).collect());
    }
    let audio=lofty::probe::Probe::open(path)?.guess_file_type()?
        .options(ParseOptions::new().read_properties(false)).read()?;
    Ok(audio.tags().iter().flat_map(|v|v.pictures().iter().cloned()).collect())
}

pub(super) fn original(path:&Path, limit: u64)->Result<Vec<u8>> {
    let pics=pictures(path)?;
    let chosen=pics.iter().filter(|p| p.data().len() as u64 <= limit).min_by_key(|p|p.pic_type()!=PictureType::CoverFront)
        .ok_or_else(||anyhow::anyhow!("내장된 표지를 찾을 수 없습니다."))?;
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
