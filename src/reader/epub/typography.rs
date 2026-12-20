//! Measurements in document coordinates. Padding, paragraph spacing and
//! running furniture keep their physical size when reader zoom changes.
use super::{Layout,css::{Align,Style,Wrap},font::{Glyph,Shaper}};

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Typography {
    pub align:usize,
    pub spacing:f32,
    pub paragraph:f32,
    pub unit:f32,
    pub character_wrap:bool,
    pub vertical:bool,
    pub header:bool,
    pub footer:bool,
}

impl Default for Typography {
    fn default()->Self {
        Self{align:0,spacing:0.,paragraph:28.,unit:1.,character_wrap:false,vertical:false,header:true,footer:true}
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

    pub(super) fn heading(self)->f32 {
        if !self.optimized {return 0.;}
        self.typesetting().map_or(51.,|t|if t.header {(18.*self.leading+14.)*t.unit}else{0.})
    }

    pub(super) fn folio(self)->f32 {
        if !self.optimized {return 0.;}
        self.typesetting().map_or(47.,|t|if t.footer {56.*t.unit}else{0.})
            .min((self.height-2.*self.pad_y-self.font_size*self.leading).max(0.))
    }

    pub(super) fn unit(self)->f32 {self.typesetting().map_or(1.,|t|t.unit)}
}

pub(super) fn label(fonts:&mut Shaper<'_>,layout:Layout,text:&str,size:f32,baseline:f32)->Vec<Glyph> {
    let max=((layout.width-layout.pad_x*2.)/size).floor().max(1.) as usize;
    let mut value=text.chars().take(max).collect::<String>();
    if text.chars().count()>max {value.pop();value.push('…');}
    let mut glyphs=vec![];
    let mut style=Style::root(layout);
    style.size=size;
    style.space=0.;
    // Logical vertical columns reserve the physical footer before composing the header.
    if layout.typesetting().is_some_and(|t|t.footer) {style.vertical_flow=false;}
    style.ink=if layout.paper<0x808080 {0xb1b1b1}else{0x5d6064};
    fonts.shape(&value,style,0,&mut glyphs);
    let mut x=(layout.width-glyphs.iter().map(|g|g.advance).sum::<f32>())*0.5;
    for g in &mut glyphs {
        g.x+=x;
        g.y+=baseline;
        x+=g.advance;
    }
    glyphs
}
