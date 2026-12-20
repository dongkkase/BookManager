//! Bounded per-reader playback history. Digests include the actual spoken
//! segments, role styles and credential revision. No PCM is persisted.
use sha2::{Digest,Sha256};
use anyhow::Result;
use std::{collections::VecDeque,sync::{Arc,Mutex}};

#[derive(Clone)]
pub(super) struct Samples {
    pub data:Arc<[f32]>,
    pub rate:u32,
    pub channels:u16,
    pub fallback:bool,
}

#[derive(Clone,Copy,PartialEq)]
pub(super) struct Key([u8;32]);

impl Key {
    pub fn new(data:&impl serde::Serialize)->Result<Self> {
        Ok(Self(Sha256::digest(serde_json::to_vec(data)?).into()))
    }
}

type Entries=VecDeque<(Key,Vec<Samples>)>;
const LIMIT:usize=48*1024*1024/4;

#[derive(Default,Clone)]
pub(crate) struct History(Arc<Mutex<Entries>>);

impl History {
    pub(super) fn get(&self,key:Key)->Option<Vec<Samples>> {
        let mut entries=self.0.lock().ok()?;
        let i=entries.iter().position(|(k,_)|*k==key)?;
        let entry=entries.remove(i)?;
        let result=entry.1.clone();
        entries.push_front(entry);
        Some(result)
    }

    pub(super) fn store(&self,key:Key,data:Vec<Samples>) {
        if data.is_empty() {return;}
        if let Ok(mut entries)=self.0.lock() {
            entries.retain(|(k,_)|*k!=key);
            entries.push_front((key,data));
            while entries.len()>4 || entries.iter().flat_map(|(_,items)|items).map(|v|v.data.len()).sum::<usize>()>LIMIT {
                entries.pop_back();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eviction_preserves_recent_visits_and_voice_is_part_of_the_key()->Result<()> {
        let h=History::default();
        let add=|i|h.store(Key::new(&(i,"M1")).unwrap(),vec![Samples{data:Arc::from([1.]),rate:44100,channels:1,fallback:false}]);
        for i in 0..4 {add(i);}
        assert!(h.get(Key::new(&(0,"F1"))?).is_none());
        assert!(h.get(Key::new(&(0,"M1"))?).is_some());
        add(4);
        assert!(h.get(Key::new(&(1,"M1"))?).is_none());
        assert!(h.get(Key::new(&(0,"M1"))?).is_some());
        Ok(())
    }
}
