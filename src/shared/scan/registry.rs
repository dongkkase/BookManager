use super::*;

#[derive(Clone,Debug,Eq,PartialEq)]
pub(crate) struct Registration {
    pub path:PathBuf,
    pub alias:String,
    pub group:String,
}

impl Registration {
    pub(crate) fn title(&self)->String {
        if !self.alias.trim().is_empty() {return self.alias.trim().to_owned();}
        self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().nfc().collect()
    }

    pub(crate) fn new(path:PathBuf)->Self {Self{path,alias:String::new(),group:String::new()}}
}

fn signature(path:&Path)->Result<String> {
    let s=key(path)?;
    Ok(if cfg!(windows) {s.to_lowercase()} else {s})
}

pub(super) fn paths(value:&Value)->Result<Vec<PathBuf>> {
    value["libraries"].as_array().context("기존 서재 설정이 없습니다.")?.iter()
        .map(|v|key(Path::new(v.as_str().context("서재 경로를 확인하세요.")?)).map(PathBuf::from)).collect()
}

pub(crate) fn parse(value:&Value)->Result<Vec<Registration>> {
    let mut entries=HashMap::new();
    for item in value["library_entries"].as_array().into_iter().flatten() {
        if let Some(s)=item["path"].as_str() {entries.insert(signature(Path::new(s))?,item);}
    }
    let mut rows=Vec::new();
    for path in paths(value)? {
        let mut record=Registration::new(path);
        if let Some(v)=entries.get(&signature(&record.path)?) {
            record.alias=v["alias"].as_str().unwrap_or_default().into();
            record.group=v["group"].as_str().unwrap_or_default().into();
        }
        rows.push(record);
    }
    Ok(rows)
}

#[derive(Clone, Copy, Default)]
enum ScanRecord {
    #[default]
    Missing,
    Scanning(Option<i64>),
    Cancelled,
    Failed,
    Ready { untracked_mtime: Option<f64> },
}

#[derive(Clone,Default)]
pub(crate) struct Status {
    record: ScanRecord,
    pub checked:Option<i64>,
    pub label:&'static str,
    pub retry:bool,
    pub total:usize,
    pub indexed:usize,
    pub running:bool,
}

impl Status {
    pub(crate) fn refresh(&mut self, root: &Registration, now: i64) {
        let mtime = root.path.symlink_metadata().ok().filter(fs::Metadata::is_dir).and_then(|v| millis(&v).ok());
        self.running = matches!(self.record, ScanRecord::Scanning(last) if live(last, now));
        self.label = match self.record {
            ScanRecord::Scanning(_) if self.running => "진행 중",
            ScanRecord::Scanning(_) | ScanRecord::Cancelled => "중단됨",
            ScanRecord::Failed => "오류",
            ScanRecord::Missing => "인덱스 없음",
            ScanRecord::Ready { untracked_mtime: Some(previous) } if mtime.is_some_and(|v| v > previous + 2.) => "변경 감지",
            ScanRecord::Ready { .. } => "",
        };
        self.retry = !self.label.is_empty() && !self.running;
        if mtime.is_none() && !self.running { self.label = "연결 끊김"; }
    }

    pub fn text(&self, include_year: bool) -> String {
        use crate::interface::{tr,format};
        let label = match self.label {
            "진행 중" => "인덱싱 중",
            "중단됨" => "스캔 중단됨",
            "오류" => "스캔 실패",
            "변경 감지" => "",
            other => other,
        };
        if !label.is_empty() { return tr(label).into(); }
        let Some(t)=self.checked else {return tr("인덱스 없음").into();};
        let d=(chrono::Utc::now().timestamp()-t).max(0);
        match d {
            0..60=>tr("방금 전").into(),
            60..3600=>format("{}분 전",&[&(d/60).to_string()]),
            3600..86400=>format("{}시간 전",&[&(d/3600).to_string()]),
            _=>chrono::DateTime::from_timestamp(t, 0).map(|time| time.with_timezone(&chrono::Local)
                .format(if include_year { "%Y-%m-%d" } else { "%m.%d" }).to_string())
                .unwrap_or_else(|| tr("인덱스 없음").into()),
        }
    }
}

impl Shared {
    pub(crate) fn registrations(&self)->Result<Vec<Registration>> {
        parse(&import::settings(&self.0.source.join("config.json"),&self.0.source)?)
    }

    pub(crate) fn register(&self,expected:&[Registration],next:&[Registration])->Result<Vec<PathBuf>> {
        self.register_with(expected,next,|_|Ok(())).map(|(_,scan)|scan)
    }

    // Validate new roots before taking the settings lock. A concurrent change
    // to either part of the draft must abort the entire save.
    pub(in crate::shared) fn register_with<T>(
        &self,expected:&[Registration],next:&[Registration],edit:impl FnOnce(&mut Value)->Result<T>,
    )->Result<(T,Vec<PathBuf>)> {
        let mut seen=HashSet::new();
        let mut paths=Vec::new();
        for item in next {
            ensure!(seen.insert(signature(&item.path)?),"이미 등록된 라이브러리입니다.");
            ensure!([&item.group,&item.alias].iter().all(|v|v.chars().count()<=256 && !v.contains(char::is_control)),
                "별칭과 그룹 이름은 256자 이내로 입력하세요.");
            if !expected.iter().any(|v|v.path==item.path) {
                ensure!(item.path.symlink_metadata().is_ok_and(|m|m.is_dir()) && item.path.read_dir().is_ok(),
                    "추가할 라이브러리의 실제 폴더를 확인하세요.");
            }
            paths.push(key(&item.path)?);
        }
        let previous=expected.iter().map(|r|signature(&r.path)).collect::<Result<HashSet<_>>>()?;
        let changed=previous!=seen;
        let mut scan=Vec::new();
        let mut settings=self.settings()?;
        let saved={
            let raw=&mut settings.value;
            ensure!(parse(raw)?==expected,"다른 창에서 라이브러리 설정을 변경했습니다. F5로 다시 읽으세요.");
            if changed {
                raw["last_tab_id"]=Value::String("folder".into());
                raw["last_tab_index"]=Value::from(0);
                scan=next.iter().map(|r|r.path.clone()).collect();
                if let Some(priority)=raw["last_selected_library"].as_str().and_then(|s|signature(Path::new(s)).ok())
                    && let Some(i)=scan.iter().position(|p|signature(p).is_ok_and(|key|key==priority)){
                    scan[..=i].rotate_right(1);
                }
            }
            let entries=raw["library_entries"].as_array().cloned().unwrap_or_default();
            let mut updated=Vec::new();
            for (item,path) in next.iter().zip(&paths) {
                let mut entry=entries.iter().find(|v|v["path"].as_str().is_some_and(|s|
                    key(Path::new(s)).ok().as_ref()==Some(path))).cloned().unwrap_or_else(||serde_json::json!({}));
                entry["path"]=Value::String(path.clone());
                entry["alias"]=Value::String(item.alias.trim().to_owned());
                entry["group"]=Value::String(item.group.trim().to_owned());
                updated.push(entry);
            }
            raw["libraries"]=serde_json::json!(paths);
            raw["dup_check_folders"]=serde_json::json!(paths);
            raw["library_entries"]=Value::Array(updated);
            edit(raw)?
        };
        settings.commit(||Ok((saved,scan)))
    }

    pub(crate) fn states(&self,db:&Connection,roots:&[Registration])->Result<Vec<Status>> {
        if !paths::has(db,"library_scan_state","last_checked_at")? {return Ok(vec![]);}
        let fingerprint = if paths::has(db, "library_scan_state", "fingerprint")? {
            "coalesce(fingerprint,'')"
        } else { "''" };
        let mut q=db.prepare(&format!("SELECT status,last_scanned_at,last_checked_at,coalesce(root_mtime,0),
            coalesce(file_count,0),coalesce(indexed_count,0),{fingerprint} FROM library_scan_state
            WHERE library_path IN (?1,?2) ORDER BY library_path=?1 DESC,last_checked_at DESC LIMIT 1"))?;
        let mut out=Vec::new();
        for reg in roots {
            let path=key(&reg.path)?;
            let mut status=Status::default();
            let mut rows=q.query(params![path,path.nfc().collect::<String>()])?;
            if let Some(row)=rows.next()? {
                let field=|i|row.get_ref(i).ok().and_then(|v|v.as_str().ok()).unwrap_or_default();
                status.checked=chrono::DateTime::parse_from_rfc3339(field(1)).ok().map(|d|d.timestamp());
                status.total=row.get(4)?;
                status.indexed=row.get(5)?;
                let previous:f64=row.get(3)?;
                status.record = match field(0) {
                    "scanning" => ScanRecord::Scanning(heartbeat(field(2))),
                    "error" => ScanRecord::Failed,
                    "cancelled" => ScanRecord::Cancelled,
                    _ if status.checked.is_none() => ScanRecord::Missing,
                    _ => ScanRecord::Ready { untracked_mtime: field(6).is_empty().then_some(previous) },
                };
            }
            status.refresh(reg, chrono::Utc::now().timestamp_millis());
            out.push(status);
        }
        Ok(out)
    }
}
