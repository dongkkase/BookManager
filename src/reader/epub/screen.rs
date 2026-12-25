//! A single chapter in device CSS pixels. Display zoom never changes its viewport.
use super::*;
use container::{Archive,Section};

pub struct Screen {
    pub path:String,
    pub html:String,
    pub styles:Vec<(String,Arc<str>)>,
    pub resources:Vec<(String,Arc<[u8]>)>,
}

impl Screen {
    pub fn open(self,width:u16,height:u16,dark:bool)->Result<Document> {
        let spine=vec![Section{path:self.path,html:self.html.into(),leading_bom:false,layout:Default::default()}];
        let mut files=self.resources;
        files.extend(self.styles.iter().map(|(path,css)|(path.clone(),Arc::from(css.as_bytes()))));
        let package=Package{overlays:Default::default(),spine,styles:self.styles,toc:vec![],added_cover:false,archive:Archive::editing(files)};
        let layout=Layout{
            width:width.into(),height:height.into(),pad_x:0.,pad_y:0.,
            tint:dark,paper:if dark {0x1e2127} else {0xffffff},ink:if dark {0xe5e5e5} else {0},
            ..Layout::default()
        };
        Document::with_package(package,layout)
    }
}

impl Document {
    /// Start offsets plus the final edge. Trim the unused part of a raster
    /// only after accounting for floating images and the last baseline.
    pub fn scroll_offsets(&self)->Vec<f32> {
        let height=self.layout.height;
        let mut result=Vec::with_capacity(self.pages.len()+1);
        let mut y=0.;
        for (i,page) in self.pages.iter().enumerate() {
            result.push(y);
            let bottom=page.pictures.iter().map(|(_,r)|r.y+r.h)
                .chain(page.glyphs.iter().map(|g|g.y+0.28*g.size)).fold(page.consumed,f32::max);
            let min=if i+1==self.pages.len() {1.} else {height*0.5};
            y+=bottom.ceil().clamp(min,height);
        }
        result.push(y.max(height));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_css_uses_actual_width_height_and_orientation_including_rotation() {
        let at=|width,height|{
            let css="p {display:none} @media screen and (min-width : 817px) and (max-height:961px) and (orientation: portrait) {#portrait{display:block}} @media print, only screen and (height:817px) and (orientation:landscape) {#land{display:block}}";
            let screen=Screen{path:"EPUB/text/c.xhtml".into(),html:r#"<html><head><link rel="stylesheet" href="../styles/book.css"/></head><body><h1>T</h1><p id="portrait">A</p><p id="land">B</p></body></html>"#.into(),
                styles:vec![("EPUB/styles/book.css".into(),css.into())],resources:vec![]};
            let mut doc=screen.open(width,height,false).unwrap();
            assert_eq!(doc.scroll_offsets(),[0.,f32::from(height)]);
            doc.text(0).unwrap().value.split_whitespace().collect::<String>()
        };
        assert_eq!(at(817,961),"TA");
        assert_eq!(at(961,817),"TB");
        assert_eq!(at(817,962),"T");
        assert_eq!(at(816,961),"T");
    }
}
