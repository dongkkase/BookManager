use super::{Column, table};
use crate::{Desk, Entry, Library, Menu, import, interface};
use anyhow::{Context as _, Result, ensure};
use gpui::{Context, PromptLevel, Window};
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
    #[cfg(feature = "visual-checks")]
    pub(crate) fn csv_fixture(&self) -> String {
        let rows = self.browser.export_rows();
        assert!(self.automated && rows.len() <= 100);
        String::from_utf8(chunk(&self.lib, rows, &self.table.saved.columns, true, self.browser.route)).unwrap()
    }

    fn csv_result(&mut self, result: Result<&str>, w: &mut Window, cx: &mut Context<Self>) {
        let (level, title, message) = match result {
            Ok(msg) => (PromptLevel::Info, "소장 목록 CSV 저장", interface::tr(msg).to_owned()),
            Err(error) => (PromptLevel::Critical, "오류", format!("{}:\n{}",
                interface::tr("오류가 발생했습니다"), interface::tr(&error.to_string()))),
        };
        if self.automated { self.message(message, cx); }
        else { drop(w.prompt(level, interface::tr(title), Some(&message), &[interface::tr("확인")], cx)); }
    }

    pub fn export_table(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        if self.table.exporting { self.message("CSV 저장이 진행 중입니다.", cx); return; }
        if self.browser.export_rows().is_empty() { self.csv_result(Ok("내보낼 데이터가 없습니다."), w, cx); return; }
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
            let _ = desk.update_in(cx, |s,w,cx| {
                s.table.exporting = false;
                match run {
                    Err(e) => s.csv_result(Err(e), w, cx),
                    Ok(true) => s.csv_result(Ok("CSV 데이터 내보내기가 완료되었습니다."), w, cx),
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
        assert_eq!(text, "\"제목\",\"용량\"\r\n\"목록2\",\"6\"\r\n\"목록10\",\"6\"\r\n");
        Ok(())
    }
    #[test]
    fn exported_dates_counts_and_collection_paths_keep_their_original_values() -> Result<()> {
        use crate::{Route, columns::Layouts, library::Collection};
        let home = tempfile::tempdir()?;
        std::fs::write(home.path().join("여름.txt"), "본문")?;
        let mut lib = Library::local(vec![home.path().to_owned()])?;
        let book = &mut lib.books[0];
        book.author = "이슬".into();
        book.created_ms = 1_700_000_000_100;
        book.modified_ms = 1_700_000_000_900;
        let mut cols = Layouts::default().columns;
        for (i, col) in cols.iter_mut().enumerate() {
            col.visible = matches!(i, 3 | 5 | 6 | 9 | 12 | 13 | 15);
        }
        let export = |lib: &Library| chunk(lib, &[Entry::Book(0)], &cols, false, Route::All);
        assert_eq!(export(&lib), concat!(r#""0","6","2023-11-14T22:13:20.100Z","여름","이슬","#,
            r#""2023-11-14T22:13:20.900Z","이슬""#, "\r\n").as_bytes());
        lib.duplicate_counts.insert(0, 1234);
        assert_eq!(table::text(&lib, Entry::Book(0), 3, true, Route::All), "1234");
        lib.collections.push(Collection {
            name: "주말".into(), created_at: "2026-12-28T06:11:51.822Z".into(), ..Default::default()
        });
        lib.collections[0].files.push(0);
        let display = |i| table::text(&lib, Entry::Collection(0), i, false, Route::Collections);
        assert_eq!(display(5), "폴더 0개 · 파일 1개");
        assert_eq!(display(17), "컬렉션");
        assert_eq!(crate::interface::with_language(2, || display(5)), "フォルダー 0 件 · ファイル 1 件");
        cols[17].visible = true;
        let list = chunk(&lib, &[Entry::Collection(0)], &cols, false, Route::Collections);
        assert_eq!(list, concat!(r#""0","0","2026-12-28T06:11:51.822Z","주말","","","","컬렉션""#, "\r\n").as_bytes());
        Ok(())
    }

    #[test]
    fn csv_status_cells_follow_the_viewer_and_keep_unread_rows_empty() -> Result<()> {
        let home = tempfile::tempdir()?;
        std::fs::write(home.path().join("진행.txt"), "본문")?;
        let mut lib = Library::local(vec![home.path().to_owned()])?;
        let mut cols = super::super::Layouts::default().columns;
        for (i, col) in cols.iter_mut().enumerate() { col.visible = i < 3; }
        let row = |lib: &Library| chunk(lib, &[Entry::Book(0)], &cols, true, crate::Route::All);
        let header = "\"읽기현황\",\"책갈피현황\",\"커버\"\r\n";
        assert_eq!(row(&lib), format!("{header}\"\",\"\",\"\"\r\n").as_bytes());
        lib.books[0].percent = 23;
        lib.books[0].marks = 310;
        lib.books[0].cover = Some(0);
        assert_eq!(row(&lib), format!("{header}\"읽는 중\",\"책갈피 310개\",\"커버 이미지\"\r\n").as_bytes());
        lib.books[0].percent = 100;
        assert_eq!(row(&lib), format!("{header}\"모두 읽음\",\"책갈피 310개\",\"커버 이미지\"\r\n").as_bytes());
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
