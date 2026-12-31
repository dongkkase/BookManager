//! Measurements in document coordinates. Padding, paragraph spacing and
//! running furniture keep their physical size when reader zoom changes.
use super::{Layout,css::{Align,Style,Wrap},font::{Glyph,Shaper}};

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Typography {
    pub align:usize,
    pub spacing:f32,
    pub paragraph:f32,
    pub unit:f32,
    /// The viewer language supplies the shaping language of untagged TXT.
    pub language: Option<&'static str>,
    pub character_wrap:bool,
    pub vertical:bool,
    pub header:bool,
    pub footer:bool,
}

impl Default for Typography {
    fn default()->Self {
        Self{align:0,spacing:0.,paragraph:28.,unit:1.,language:None,character_wrap:false,vertical:false,header:true,footer:true}
    }
}

impl Typography {
    pub(super) fn alignment(self)->Align {
        match self.align {1=>Align::Justify,2=>Align::Right,_=>Align::Left}
    }

    pub(super) fn wrap(self)->Wrap {
        if self.character_wrap {Wrap::All}else{Wrap::Keep}
    }
}

impl Layout {
    pub(super) fn typesetting(self)->Option<Typography> {
        if self.optimized {self.typography}else{None}
    }

    pub(super) fn continuous(self) -> bool {
        self.scroll.is_some() && !self.vertical()
    }

    pub(super) fn text_width(self) -> f32 {
        self.scroll.map(|s| s.width).filter(|w| self.continuous() && (80.0..=8192.).contains(w)).unwrap_or(self.width)
    }

    pub(super) fn scroll_leading(self) -> f32 {
        // The browser stores line boxes in 1/64 CSS pixels. Quantize each
        // line before accumulating the offset of the next chapter.
        let unit = self.unit();
        (self.font_size * self.leading * 64. / unit).floor() * unit / 64.
    }

    pub(super) fn chapter_size(self, body: f32, first: bool, last: bool) -> super::Size {
        let gap = self.typesetting().map_or(0., |t| t.paragraph);
        let top = if first { self.pad_y } else { 0. };
        let bottom = if last { self.pad_y + self.folio() } else { 0. };
        super::Size { w: self.text_width(), h: top + body + gap * 2. + self.unit() + bottom }
    }

    pub(super) fn divider(self, size: super::Size, last: bool) -> super::Rect {
        let gap = self.typesetting().map_or(0., |t| t.paragraph);
        let bottom = if last { self.pad_y + self.folio() } else { 0. };
        super::Rect {
            x: self.pad_x, y: size.h - bottom - gap - self.unit(),
            w: size.w - self.pad_x * 2., h: self.unit(),
        }
    }

    pub(super) fn heading(self)->f32 {
        if !self.optimized {return 0.;}
        self.typesetting().map_or(51.,|t|if t.header {18. * self.leading * t.unit}else{0.})
    }

    pub(super) fn folio(self)->f32 {
        if !self.optimized {return 0.;}
        self.typesetting().map_or(47.,|t|if t.footer {56.*t.unit}else{0.})
            .min((self.height-2.*self.pad_y-self.font_size*self.leading).max(0.))
    }

    pub(super) fn unit(self)->f32 {self.typesetting().map_or(1.,|t|t.unit)}
}

// In scroll mode ViewerApp groups blocks by estimated text lines before
// the browser lays them out. The actual article can be wider than the frame
// used by that estimate, especially when the toolbar occupies several rows.
pub(super) struct ChapterBudget {
    used: f32,
    image: bool,
    columns: usize,
    gap: f32,
    limit: f32,
    line: f32,
    media: f32,
    width: f32,
}

impl ChapterBudget {
    pub(super) fn new(layout: Layout) -> Option<Self> {
        let scroll = layout.scroll?;
        let t = layout.typesetting()?;
        if t.vertical { return None; }
        let width = (layout.width - layout.pad_x * 2.).max(160. * t.unit);
        let available = (layout.height - layout.pad_y * 2. - layout.folio() - 28. * t.unit).max(220. * t.unit);
        let advance = layout.font_size * if t.character_wrap { 1. } else { 0.62 } + t.spacing;
        let columns = (width / advance.max(6. * t.unit)).floor().max(12.) as usize;
        let line = (layout.font_size * layout.leading).max(10. * t.unit);
        let safety = if scroll.height_fit { 0.94 } else { 0.96 };
        let lines = ((available / line).floor().max(8.) * safety * 1.16).floor().max(8.);
        let title = if !t.header { 0. } else if scroll.height_fit { 2. } else { 1. };
        Some(Self {
            used: 0., image: false, columns, gap: t.paragraph / line, limit: (lines - title).max(6.),
            line, media: (available * 0.62 / t.unit).floor().max(140.) * t.unit, width,
        })
    }

    pub(super) fn text(&self, block: scraper::ElementRef<'_>) -> f32 {
        let chars = block.text().map(|s| s.trim().chars().count()).sum::<usize>();
        chars.div_ceil(self.columns).max(1) as f32
    }

    pub(super) fn picture(&self, style: Style, natural: super::Size) -> f32 {
        let width = if style.width > 0. { style.width } else if style.max_width > 0. { style.max_width } else { natural.w };
        let height = if style.height > 0. { style.height } else { natural.h * self.width.min(width) / natural.w.max(1.) };
        let cost = (height.min(self.media.max(3. * self.line)) / self.line).ceil() + 1.;
        cost.clamp(3., (self.limit - 3.).max(4.))
    }

    pub(super) fn add(&mut self, cost: f32, image: bool) -> bool {
        let next = self.used + self.gap + cost;
        let split = self.used > 0. && (next > self.limit || image && self.image);
        self.used = if split || self.used == 0. { cost } else { next };
        self.image = image || !split && self.image;
        split
    }
}

pub(super) fn label(fonts: &mut Shaper<'_>, layout: Layout, text: &str, heading: bool) -> Vec<Glyph> {
    let size = if heading { 18. } else { 11. } * layout.unit();
    let (header, footer) = match layout.paper {
        0x181818 => (0xb1b1b1, 0xa0a0a0),
        0x050505 => (0xafafaf, 0x9c9c9c),
        0xf2ead9 => (0x5e594e, 0x6f695d),
        0xd8c3a0 => (0x564936, 0x5e4f3c),
        0xf7f7f7 => (0x5c5c5c, 0x6d6d6d),
        0xdfeedd => (0x4e5a4f, 0x5e6a5f),
        _ => (0x5d6064, 0x5d6064),
    };
    let max=((layout.width-layout.pad_x*2.)/size).floor().max(1.) as usize;
    let mut value=text.chars().take(max).collect::<String>();
    if text.chars().count()>max {value.pop();value.push('…');}
    let mut glyphs=vec![];
    let mut style=Style::root(layout);
    style.size=size;
    style.space=0.;
    // Logical vertical columns reserve the physical footer before composing the header.
    if layout.typesetting().is_some_and(|t|t.footer) {style.vertical_flow=false;}
    let top = if heading {
        style.ink = header;
        style.weight = 700;
        layout.pad_y
    } else {
        style.ink = footer;
        style.leading = super::css::Leading::Factor(1.);
        layout.height - 29. * layout.unit()
    };
    let baseline = top + fonts.metrics(style).above;
    fonts.shape(&value,style,0,&mut glyphs);
    let mut x=(layout.width-glyphs.iter().map(|g|g.advance).sum::<f32>())*0.5;
    for g in &mut glyphs {
        g.x+=x;
        g.y+=baseline;
        x+=g.advance;
    }
    glyphs
}
