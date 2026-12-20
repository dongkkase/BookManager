//! Text extraction runs in a killable instance of the same native executable.
use anyhow::{Result, ensure};
use leaf::{Source as _, pdf};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet, io::{self, BufRead, Read, Write}, path::{Path,PathBuf},
    process::{Child, Command, Stdio}, sync::{Arc, LazyLock, atomic::{AtomicBool, Ordering}, mpsc},
    time::{Duration, Instant},
};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

const TXT_BYTES: u64 = 32 * 1024 * 1024;
const PDF_BYTES: u64 = 256 * 1024 * 1024;
const WORDS: usize = 100_000;
const WORD_BYTES: usize = 256;
const TOTAL_BYTES: usize = 4 * 1024 * 1024;
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}\p{M}]+").unwrap());

fn tokens(text: &str, mut accept: impl FnMut(&str) -> bool) {
    let normalized = text.nfkc().collect::<String>().to_lowercase();
    for part in WORD.find_iter(&normalized) {
        let word = part.as_str();
        if word.chars().any(|c| matches!(c, 'ぁ'..='ヿ' | '㐀'..='鿿')) {
            for item in word.unicode_words() {
                if !accept(item) { return; }
            }
        } else if !accept(word) { break; }
    }
}

pub fn literal_query(text: &str) -> Result<String> {
    ensure!(text.len() <= 4096, "검색어를 짧게 입력하세요.");
    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    tokens(text, |word| {
        if seen.insert(word.to_owned()) { keys.push(format!("\"{word}\"*")); }
        keys.len() <= 128
    });
    ensure!(keys.len() <= 128, "검색어를 128개 이하로 입력하세요.");
    Ok(keys.join(" AND "))
}

#[derive(Default)]
struct Accumulator {
    words: HashSet<String>,
    size: usize,
    truncated: bool,
    any_text: bool,
}

impl Accumulator {
    fn add(&mut self, text: &str) -> bool {
        self.any_text |= !text.trim().is_empty();
        tokens(text, |word| {
            if word.len() > WORD_BYTES { self.truncated = true; return true; }
            if self.words.contains(word) { return true; }
            if self.words.len() >= WORDS || self.size + word.len() > TOTAL_BYTES {
                self.truncated = true;
                return false;
            }
            self.words.insert(word.to_owned());
            self.size += word.len();
            true
        });
        !self.truncated
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Terms {
    pub status: String,
    pub words: Vec<String>,
}

impl Terms {
    pub fn empty(status: &str) -> Self { Self { status: status.into(), words: vec![] } }
}

fn encrypted_epub(source: &leaf::BookBytes) -> Result<bool> {
    let mut zip = zip::ZipArchive::new(io::Cursor::new(source.as_ref()))?;
    let mut xml = String::new();
    match zip.by_name("META-INF/encryption.xml") {
        Ok(item) => { item.take(1024 * 1024 + 1).read_to_string(&mut xml)?; }
        Err(zip::result::ZipError::FileNotFound) => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    ensure!(xml.len() <= 1024 * 1024, "암호화 정보가 너무 큽니다.");
    let doc = roxmltree::Document::parse(&xml)?;
    for block in doc.descendants().filter(|n| n.has_tag_name("EncryptedData")) {
        let mut refs = block.descendants().filter_map(|n| n.attribute("URI")).peekable();
        if refs.peek().is_none() || refs.any(|uri| {
            !matches!(uri.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str(), "ttf" | "otf" | "woff" | "woff2")
        }) { return Ok(true); }
    }
    Ok(false)
}

pub fn extract(path: &Path) -> Result<Terms> {
    let (file,meta) = leaf::book_file::locate(path)?;
    ensure!(meta.is_file(), "일반 문서만 추출할 수 있습니다.");
    let kind = file.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let mut acc = Accumulator::default();
    match kind.as_str() {
        "txt" => {
            let mut data = Vec::new();
            leaf::book_file::open(&file)?.take(TXT_BYTES).read_to_end(&mut data)?;
            if data.iter().all(u8::is_ascii_whitespace) { return Ok(Terms::empty("empty")); }
            let limited = meta.len() > data.len() as u64;
            if limited && let Err(error) = std::str::from_utf8(&data) && error.error_len().is_none() {
                data.truncate(error.valid_up_to());
            }
            let text = leaf::epub::decode_text(data)?;
            acc.add(&text);
            acc.truncated |= limited;
        }
        "epub" => {
            let data = leaf::load_book(&file)?;
            if encrypted_epub(&data)? { return Ok(Terms::empty("encrypted")); }
            leaf::epub::spine_text(data, |text| acc.add(text))?;
        }
        "pdf" => {
            if meta.len() > PDF_BYTES { return Ok(Terms::empty("unsupported")); }
            let document = match pdf::Pdf::new(Arc::new(leaf::load_book(&file)?)) {
                Ok(v) => v,
                Err(e) if e.to_string().contains("decrypt") => return Ok(Terms::empty("encrypted")),
                Err(e) => return Err(e.into()),
            };
            let mut pdf = pdf::Document::new(&document)?;
            for page in 0..pdf.meta().sizes.len() {
                let text = pdf.text(page)?;
                if !acc.add(&text.value) { break; }
            }
        }
        _ => return Ok(Terms::empty("unsupported")),
    }
    let status = if acc.truncated { "truncated" } else if !acc.any_text { "ocr_required" }
        else if acc.words.is_empty() { "empty" } else { "ok" };
    let mut words: Vec<_> = acc.words.into_iter().collect();
    // Tokens in the search cache do not retain a book's original word order.
    words.sort_unstable();
    Ok(Terms { status: status.into(), words })
}

pub fn serve() -> Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for input in io::stdin().lock().lines() {
        let line = input?;
        ensure!(line.len() < 524288, "문서 경로가 너무 깁니다.");
        let file: PathBuf = serde_json::from_str(&line)?;
        let terms = std::panic::catch_unwind(|| extract(&file)).ok().and_then(Result::ok)
            .unwrap_or_else(|| Terms::empty("failed"));
        serde_json::to_writer(&mut out, &terms)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

pub struct Worker {
    child: Child,
    replies: mpsc::Receiver<Terms>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Worker {
    pub fn start() -> Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.arg("--content-worker").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let input = child.stdout.take().unwrap();
        let (tx,replies) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reader = io::BufReader::new(input);
            loop {
                let mut data = Vec::new();
                if reader.by_ref().take(8 * 1024 * 1024).read_until(b'\n', &mut data).is_err()
                    || data.last() != Some(&b'\n') { break; }
                let Ok(terms) = serde_json::from_slice(&data) else { break; };
                if tx.send(terms).is_err() { break; }
            }
        });
        Ok(Self { child, replies })
    }

    pub fn request(&mut self, path: &Path, stop: &AtomicBool) -> Result<Terms> {
        let input = self.child.stdin.as_mut().unwrap();
        serde_json::to_writer(&mut *input,path)?;
        input.write_all(b"\n")?;
        input.flush()?;
        let seconds = match path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase().as_str() {
            "pdf" => 180, "epub" => 90, _ => 30,
        };
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            ensure!(!stop.load(Ordering::Relaxed), "중단했습니다.");
            ensure!(Instant::now() < end, "문서 읽기 제한 시간을 초과했습니다.");
            match self.replies.recv_timeout(Duration::from_millis(100)) {
                Ok(terms) => return Ok(terms),
                Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("문서를 읽지 못했습니다."),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}
