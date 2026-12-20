use super::{Column, table};
use crate::{Desk, Entry, Library, Menu, import, number};
use anyhow::{Context as _, Result, ensure};
use gpui::{Context, Window};
use std::{io::{BufWriter, Write}, path::{Path,PathBuf}};
use tempfile::NamedTempFile;

pub(crate) fn cell(out: &mut impl Write, text: &str) -> std::io::Result<()> {
    out.write_all(b"\"")?;
    // A displayed title can be interpreted as a spreadsheet formula even when quoted.
    if text.trim_start_matches(|c:char| c=='\u{feff}' || c.is_whitespace()).starts_with(['=', '+', '-', '@']) || text.starts_with(['\t','\r','\n']) {
        out.write_all(b"'")?;
    }
    let mut parts = text.split('"');
    if let Some(start) = parts.next() { out.write_all(start.as_bytes())?; }
    for part in parts {
        out.write_all(b"\"\"")?;
        out.write_all(part.as_bytes())?;
    }
    out.write_all(b"\"")
}

fn chunk(lib: &Library, entries: &[Entry], columns: &[Column], header: bool, route: crate::Route) -> Vec<u8> {
    let mut out = Vec::new();
    let visible: Vec<_> = columns.iter().filter(|v| v.visible).collect();
    let mut row = |entry: Option<Entry>| {
        for (index, col) in visible.iter().enumerate() {
            if index > 0 { out.push(b','); }
            if let Some(e) = entry {
                cell(&mut out, &table::text(lib, e, col.index(), true, route)).unwrap();
            } else { cell(&mut out, col.label()).unwrap(); }
        }
        out.extend_from_slice(b"\r\n");
    };
    if header { row(None); }
    for &entry in entries { row(Some(entry)); }
    out
}

fn destination(path: &Path, ext: &str) -> PathBuf {
    if path.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)) { return path.to_owned(); }
    let mut value = path.as_os_str().to_owned();
    value.push(".");
    value.push(ext);
    value.into()
}

struct Export {
    temp: BufWriter<NamedTempFile>,
    target: PathBuf,
    before: Option<import::Identity>,
}

impl Export {
    fn new(chosen: &Path) -> Result<Self> {
        Self::prepare(chosen,"csv")
    }

    fn prepare(chosen: &Path, ext: &str) -> Result<Self> {
        let target = destination(chosen,ext);
        let before = import::identity(&target)?;
        ensure!(chosen == target || before.is_none(), "같은 이름의 파일이 있습니다. 파일명을 다시 선택하세요.");
        let parent = target.parent().context("저장 폴더를 확인하세요.")?;
        let mut temp = BufWriter::new(NamedTempFile::new_in(parent)?);
        if ext=="csv" { temp.write_all(&[0xef, 0xbb, 0xbf])?; }
        Ok(Self { temp, target, before })
    }

    fn finish(mut self) -> Result<()> {
        self.temp.flush()?;
        let file = self.temp.into_inner()?;
        file.as_file().sync_all()?;
        ensure!(import::identity(&self.target)? == self.before, "저장 중에 대상 파일이 바뀌었습니다.");
        if self.before.is_some() { file.persist(self.target)?; }
        else { file.persist_noclobber(self.target)?; }
        Ok(())
    }
}

pub(crate) fn write_report(chosen: &Path, ext: &str, data: &[u8]) -> Result<()> {
    let mut file = Export::prepare(chosen,ext)?;
    file.temp.write_all(data)?;
    file.finish()
}

impl Desk {
    pub fn export_table(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        if self.table.exporting { self.message("CSV 저장이 진행 중입니다.", cx); return; }
        if self.browser.export_rows().is_empty() { self.message("내보낼 항목이 없습니다.", cx); return; }
        let home = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
        let choice = cx.prompt_for_new_path(&home, Some("My_Library_Export.csv"));
        let count = self.browser.export_rows().len();
        let generation = self.generation;
        let revision = self.browser.revision;
        let layout = self.table.saved.columns.clone();
        self.table.exporting = true;
        cx.spawn_in(w, async move |desk,cx| {
            let run = async {
                let Some(path) = choice.await?? else { return Ok::<_,anyhow::Error>(false) };
                let mut output = cx.background_executor().spawn(async move { Export::new(&path) }).await?;
                for start in (0..count).step_by(400) {
                    let bytes = desk.update(cx, |s,_| {
                        ensure!(s.generation == generation && s.browser.revision == revision && s.browser.export_rows().len() == count,
                            "목록이 변경되어 내보내기를 취소했습니다.");
                        Ok::<_,anyhow::Error>(chunk(&s.lib, &s.browser.export_rows()[start..(start+400).min(count)], &layout, start==0, s.browser.route))
                    })??;
                    output = cx.background_executor().spawn(async move {
                        output.temp.write_all(&bytes)?;
                        Ok::<_,anyhow::Error>(output)
                    }).await?;
                }
                cx.background_executor().spawn(async move { output.finish() }).await?;
                Ok(true)
            }.await;
            let _ = desk.update(cx, |s,cx| {
                s.table.exporting = false;
                match run {
                    Err(e) => s.message(crate::interface::translated!("CSV 저장 실패 · {}", crate::interface::tr(&e.to_string())),cx),
                    Ok(true) => s.message(crate::interface::translated!("목록 {}건을 CSV로 저장했습니다.", number(count)),cx),
                    Ok(false) => {}
                }
                cx.notify();
            });
        }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_uses_complete_filter_with_visible_columns_in_saved_order() -> Result<()> {
        use crate::{Browser, Route, columns::Layouts};
        let home = tempfile::tempdir()?;
        for file in ["목록10.txt","목록2.txt","제외.txt"] { std::fs::write(home.path().join(file), "본문")?; }
        let lib = Library::local(vec![home.path().to_owned()])?;
        let mut browser = Browser::for_library(&lib).0;
        browser.visit(Route::All, &lib,false);
        browser.query = "목록".into();
        browser.rebuild(&lib);
        browser.selection.choose(1,false,false,&browser.entries,&lib);
        browser.group = crate::Group::Format;
        browser.rebuild(&lib);
        browser.folded.insert(browser.groups[0].1.clone());
        browser.project_groups(&lib);
        assert!(browser.entries.is_empty());
        let mut cols = Layouts::default().columns;
        cols.swap(5,9);
        for (i,c) in cols.iter_mut().enumerate() { c.visible = i == 5 || i == 9; }
        let text = String::from_utf8(chunk(&lib,browser.export_rows(),&cols,true,browser.route))?;
        assert_eq!(text, "\"제목\",\"크기\"\r\n\"목록2\",\"6\"\r\n\"목록10\",\"6\"\r\n");
        Ok(())
    }
    #[test]
    fn csv_has_bom_korean_crlf_escaped_fields_and_refuses_changed_files() -> Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("기록.v1");
        let csv = home.path().join("기록.v1.csv");
        let mut first = Export::new(&path)?;
        cell(&mut first.temp,"단어, \"한글\"\n두 줄")?;
        first.temp.write_all(b",")?;
        cell(&mut first.temp," =SUM(1)")?;
        first.temp.write_all(b"\r\n")?;
        first.finish()?;
        assert_eq!(std::fs::read_to_string(&csv)?, "\u{feff}\"단어, \"\"한글\"\"\n두 줄\",\"' =SUM(1)\"\r\n");
        assert!(Export::new(&path).is_err());
        let next = Export::new(&csv)?;
        std::fs::write(&csv,"다른 앱에서 변경")?;
        assert!(next.finish().is_err());
        assert_eq!(std::fs::read_to_string(&csv)?, "다른 앱에서 변경");
        Ok(())
    }
}
