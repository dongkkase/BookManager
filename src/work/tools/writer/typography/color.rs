use super::*;
use crate::profile;
use serde_json::Value;

pub(in crate::work::tools::writer) const BASIC:[u32;20]=[0x000000,0x444444,0x777777,0xaaaaaa,0xdddddd,0xffffff,0x9f1239,0xdc2626,
    0xea580c,0xd97706,0xa16207,0x4d7c0f,0x15803d,0x0f766e,0x0891b2,0x2563eb,0x4338ca,0x7e22ce,0xa21caf,0xbe185d];

pub(in crate::work::tools::writer) fn hex(value:&str)->Option<String> {
    let s=value.trim();
    let s=s.strip_prefix('#').unwrap_or(s);
    if !s.bytes().all(|v|v.is_ascii_hexdigit()) {return None;}
    let text=match s.len() {
        6=>s.to_lowercase(),
        3=>s.to_lowercase().chars().flat_map(|v|[v,v]).collect(),
        _=>return None,
    };
    Some(format!("#{text}"))
}

#[derive(Clone)]
pub(in crate::work::tools::writer) struct Palette {
    path:PathBuf,
    before:Option<Vec<u8>>,
    pub values:[Option<String>;10],
}

fn read(file:&Path)->Result<Option<Vec<u8>>> {
    if !file.try_exists()? {return Ok(None);}
    ensure!(!file.is_symlink() && file.metadata()?.len()<4096,"색상 설정을 확인하세요.");
    Ok(Some(std::fs::read(file)?))
}

impl Palette {
    pub fn load(import:bool)->Result<Self> {
        let path=profile::root().join("writer-colors.json");
        let before=read(&path)?;
        let data:Value=if let Some(raw)=&before {serde_json::from_slice(raw)?}
            else if import {crate::reader::legacy::named_preferences(["bookmanager.epub-editor.colors.v1"])?.into_iter().next().unwrap_or_default()}
            else {Value::Null};
        let mut seen=std::collections::HashSet::new();
        let values=std::array::from_fn(|i|data[i].as_str().and_then(hex).filter(|v|seen.insert(v.clone())));
        Ok(Self{path,before,values})
    }
    fn save(&mut self)->Result<()> {
        profile::ensure_private(self.path.parent().context("사용자 색상 저장 경로를 확인하세요.")?)?;
        let lock=profile::open_private(&self.path.with_extension("lock"))?;
        lock.try_lock().context("다른 창에서 사용자 색상을 저장하는 중입니다.")?;
        ensure!(self.before==read(&self.path)?,"사용자 색상이 다른 창에서 변경됐습니다. 색상 창을 다시 열어 주세요.");
        let bytes=serde_json::to_vec(&self.values)?;
        profile::publish(&self.path,&bytes)?;
        self.before=Some(bytes);
        Ok(())
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn save_swatch(&mut self,remove:bool,cx:&mut Context<Self>) {
        let f=&mut self.studio_mut().typography;
        let Some(mut colors)=f.palette.clone() else {return;};
        let selected=if remove {
            let Some(i)=f.slot else {return;};
            colors.values[i]=None;
            Some(i)
        } else {
            let Some(value)=hex(&f.field.read(cx).content) else {self.message("저장할 HEX 값을 확인하세요.",cx);return;};
            if let Some(i)=colors.values.iter().position(|item|item.as_ref()==Some(&value)) {
                f.slot=Some(i);
                f.notice = Some("이미 저장된 색상입니다. 해당 색상 칸을 선택했습니다.");
                cx.notify();
                return;
            }
            let Some(i)=f.slot.or_else(||colors.values.iter().position(Option::is_none)) else {
                self.message("덮어쓸 사용자 색상 칸을 먼저 선택하세요.",cx);
                return;
            };
            colors.values[i]=Some(value);
            Some(i)
        };
        match colors.save() {
            Ok(()) => {
                f.palette = Some(colors);
                f.slot = selected;
                f.notice = Some(if remove { "저장한 색상을 삭제했습니다. 본문 색상은 유지됩니다." } else { "사용자 색상을 저장했습니다." });
            }
            Err(e)=>{f.palette=None;self.message(e.to_string(),cx);}
        }
        cx.notify();
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn triplet_color_expands_and_stale_slots_cannot_overwrite()->Result<()> {
    assert_eq!(hex(" AbC ").as_deref(),Some("#aabbcc"));
    for s in ["#abcd","##aaa","abcde","rgb(1,2,3)","fff00000"] {assert!(hex(s).is_none());}
    let dir=tempfile::tempdir()?;
    let mut current=Palette{path:dir.path().join("profile/test.json"),values:Default::default(),before:None};
    let mut stale=current.clone();
    current.values[9]=hex("#036");
    current.save()?;
    assert!(stale.save().is_err());
    assert_eq!(read(&current.path)?,current.before);
    Ok(())
}
