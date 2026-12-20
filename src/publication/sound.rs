//! Match the legacy custom TXXX, Xiph and iTunes freeform tags. Use the
//! concrete tag for each container so unrelated frames survive a round trip.
use anyhow::{Result, ensure};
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
        "flac" => Xiph(FlacFile::read_from(&mut file,opts)?.vorbis_comments().cloned().unwrap_or_default()),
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
