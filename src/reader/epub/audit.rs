//! Private QA only. Keep the run strings and paths inside the disposable profile.
use super::Document;
use serde_json::{Value, json};

impl Document {
    pub fn face_ids(&self) -> Vec<Value> {
        self.fonts.identities()
    }

    pub fn audit(&self, path: &str) -> Option<(usize, Value)> {
        let section = self.package.spine.iter().position(|s| s.path == path)?;
        let start = self.pages.partition_point(|p| p.loc.0 < section);
        let end = self.pages.partition_point(|p| p.loc.0 <= section);
        let mut images = Vec::new();
        let mut runs = Vec::new();
        let mut styles = Vec::new();
        let mut missing = 0;
        for (i, page) in self.pages[start..end].iter().enumerate() {
            for picture in &page.pictures {
                let r = picture.rect;
                images.push(json!([i,r.x,r.y,r.w,r.h]));
            }
            let mut k = 0;
            while k < page.glyphs.len() {
                let g = page.glyphs[k];
                let mut j = k + 1;
                let mut right = g.x + g.advance;
                while let Some(next) = page.glyphs.get(j) {
                    if (next.y-g.y).abs() > 0.125 || (next.x-right).abs() > 1.
                        || next.font != g.font || next.size != g.size || next.flags != g.flags
                        || next.ink != g.ink {
                        break;
                    }
                    right = next.x + next.advance;
                    j += 1;
                }
                let until = page.glyphs.get(j).map_or(page.value.len(), |n| n.offset as usize);
                let text: String = page.value[g.offset as usize..until].chars().filter(|c|
                    !c.is_whitespace() && !matches!(c,'\u{feff}'|'\u{ad}'|'\u{200b}')).collect();
                if !text.is_empty() {
                    let style = json!([g.font, g.size, g.flags, g.ink]);
                    let id = styles.iter().position(|s| s == &style).unwrap_or_else(|| {
                        styles.push(style);
                        styles.len() - 1
                    });
                    runs.push(json!([i,g.x,g.y,right-g.x,g.size,id,text]));
                    missing += page.glyphs[k..j].iter().filter(|t| t.id==0).count();
                }
                k = j;
            }
        }
        let units: Vec<_> = self.pages[start..end].iter().map(|page| page.shared_text.units).collect();
        Some((start, json!({"count":end-start,"styles":styles,"runs":runs,"images":images,"missing":missing,
            "textUnits":units})))
    }
}
