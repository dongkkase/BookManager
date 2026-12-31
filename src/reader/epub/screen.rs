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
        let package=Package{author:String::new(),overlays:Default::default(),spine,styles:self.styles,toc:vec![],added_cover:false,archive:Archive::editing(files)};
        let layout=Layout{
            width:width.into(),height:height.into(),pad_x:0.,pad_y:0.,
            tint:dark,paper:if dark {0x202124} else {0xffffff},ink:if dark {0xe8eaed} else {0},
            ..Layout::default()
        };
        Document::with_package(package,layout)
    }
}

impl Document {
    /// Audio geometry in the same CSS pixels as the chapter tiles. The
    /// editor needs no copies of glyph positions, links or page text.
    pub fn screen_cues(&self) -> impl Iterator<Item = &[Cue]> {
        self.pages.iter().map(|page| page.cues.as_slice())
    }

    /// Return the nearby caret or image position in tile CSS pixels. Only
    /// the editor's zoom needs a point. Reuse the layout without copying the
    /// whole page into a selectable text buffer on each wheel event.
    pub fn screen_zoom_anchor(&self, index: usize, point: [f32; 2]) -> [f32; 2] {
        let Some(page) = self.pages.get(index) else { return point; };
        let [x, y] = point;
        if page.pictures.iter().any(|p| p.rect.contains(x, y)) { return point; }
        // A final <p><br/></p> has a line box but no text caret. In that
        // space the browser keeps the position within the body rectangle.
        let mut best = (f32::INFINITY, f32::INFINITY);
        let mut anchor = [x, y.min(page.consumed)];
        for glyph in &page.glyphs {
            let rect = glyph.bounds();
            let vertical = (rect.y - y).max(y - rect.y - rect.h).max(0.);
            let horizontal = (rect.x - x).max(x - rect.x - rect.w).max(0.);
            let distance = (vertical, horizontal);
            if distance < best {
                best = distance;
                anchor = [if x < rect.x + rect.w * 0.5 { rect.x } else { rect.x + rect.w }, rect.y];
                if distance == (0., 0.) { break; }
            }
        }
        if let Some(line) = page.last_blank_line && y >= line && anchor[1] < line {
            return [x, y.min(page.consumed)];
        }
        anchor
    }

    /// Start offsets plus the final edge. Trim the unused part of a raster
    /// only after accounting for floating images and the last baseline.
    pub fn scroll_offsets(&self)->Vec<f32> {
        let height=self.layout.height;
        let mut result=Vec::with_capacity(self.pages.len()+1);
        let mut y=0.;
        for (i,page) in self.pages.iter().enumerate() {
            result.push(y);
            let bottom=page.pictures.iter().map(|p|p.rect.y+p.rect.h)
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
    fn screen_respects_root_and_body_paper_unless_tinted() {
        let render = |css: &str, dark| {
            let screen = Screen {
                path: "EPUB/ch.xhtml".into(),
                html: r#"<html><head><link rel="stylesheet" href="style.css"/></head><body><p>Cover</p></body></html>"#.into(),
                styles: vec![("EPUB/style.css".into(), css.into())],
                resources: vec![],
            };
            screen.open(768, 1024, dark).unwrap().pages[0].paper
        };
        assert_eq!(render("html{background:#fffdf8}", false), 0xfffdf8);
        assert_eq!(render("html{background:#fffdf8}body{background:#aabbcc}", false), 0xaabbcc);
        assert_eq!(render("html{background:#fffdf8}body{background:#aabbcc}", true), 0x202124);
    }

    #[test]
    fn zoom_distinguishes_a_blank_paragraph_from_a_short_final_line() {
        let render = |last: &str| {
            let css = "body{margin:0;padding:1.6em;font-size:1.125em;line-height:1.9} p{margin:0 0 .8em} h1{font-size:1.7em;line-height:1.35;margin:0 0 .65em;padding-bottom:.65em;border-bottom:1px solid #555}";
            let screen = Screen {
                path: "EPUB/text/c.xhtml".into(),
                html: format!(r#"<html><head><link rel="stylesheet" href="../styles/book.css"/></head><body><h1>첫 번째 장</h1>{last}</body></html>"#),
                styles: vec![("EPUB/styles/book.css".into(), css.into())],
                resources: vec![],
            };
            screen.open(768, 1024, false).unwrap()
        };
        let blank = render("<p><br /></p>");
        let [x, y] = blank.screen_zoom_anchor(0, [384., 512.]);
        assert_eq!(x, 384.);
        assert!((y - 188.).abs() < 2.);
        assert_eq!(blank.screen_zoom_anchor(0, [175., 127.]), [175., 127.]);
        let short = render("<p>하늘을 걷는 밤</p><p>창을 열면 새벽이 보였다.</p><p>아침이 왔다.</p>");
        let [x, y] = short.screen_zoom_anchor(0, [384., 512.]);
        assert!(x > 28. && x < 260.);
        assert!((y - 214.).abs() < 4.);
        let after_blank = render("<p><br /></p><p>오늘</p>");
        let [x, y] = after_blank.screen_zoom_anchor(0, [384., 512.]);
        assert!(x < 170. && y > 150.);
    }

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
