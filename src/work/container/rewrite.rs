//! Rewrite a verified set of slots. Additional indexes have no source
//! record and must supply bytes. ZIP keeps every unedited compressed stream.
use super::*;
use crate::publication::packed::rewrite;

pub fn write(source:&Path,dest:&Path,target:Kind,slots:&[Slot],mut changes:HashMap<usize,Vec<u8>>,p:&Progress)->Result<()> {
    ensure!(source!=dest && !slots.is_empty() && slots.len()<65_535,"압축 파일의 경로와 항목 수를 확인하세요.");
    let mut indexes=HashSet::new();
    let mut names=HashSet::new();
    for slot in slots {
        ensure!(indexes.insert(slot.index) && names.insert(check_name(&slot.name)?),"압축 항목이 중복되었습니다.");
    }
    ensure!(changes.keys().all(|i|indexes.contains(i)),"변경할 항목이 없습니다.");
    let kind=Kind::detect(source)?;
    if kind==Kind::Zip && target==Kind::Zip {
        return rewrite::reorder(source,dest,slots,"default",||p.stopped(),|i,_|Ok(changes.remove(&i)));
    }
    let mut archive=Archive::open(source,p)?;
    let parts=archive.unpack(p)?;
    let mut items=Vec::with_capacity(slots.len());
    let dir=tempfile::Builder::new().prefix("bookmanager-update-").tempdir()?;
    for slot in slots {
        ensure!(!p.stopped(),"작업 중단");
        let i=slot.index;
        let file=if let Some(data)=changes.remove(&i) {
            ensure!(!slot.name.ends_with(['/','\\']),"폴더를 파일로 바꿀 수 없습니다.");
            let path=dir.path().join(i.to_string());
            std::fs::write(&path,data)?;
            Some(path)
        } else {
            let entry=archive.entries.get(i).context("추가할 내용이 없습니다.")?;
            if entry.directory {None} else {Some(parts.path(i).context("본문을 읽을 수 없습니다.")?.to_owned())}
        };
        items.push(Item{name:slot.name.clone(),file});
    }
    let comment=if kind==target && kind!=Kind::Seven {archive.comment()?} else {Vec::new()};
    pack(target,dest,&items,&comment,false,p)
}
