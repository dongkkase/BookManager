//! Coordinates are fractions of the entire, transformed source, never of
//! the current preview. Cropping therefore keeps masks attached to pixels.
pub(super) const MAX_SIDE:u32=8192;
pub(super) const MAX_PIXELS:u64=32*1024*1024;
pub(super) const MAX_MASKS:usize=100;
pub(super) type Size=(u32,u32);

pub(super) fn limited((w,h):Size)->Size {
    let (w,h)=(w.max(1) as f64,h.max(1) as f64);
    let scale=(MAX_SIDE as f64/w.max(h)).min((MAX_PIXELS as f64/(w*h)).sqrt()).min(1.);
    (((w*scale) as u32).max(1),((h*scale) as u32).max(1))
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Transform {Turn,Horizontal,Vertical}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Area {
    pub x:f32,
    pub y:f32,
    pub w:f32,
    pub h:f32,
}

impl Area {
    pub const FULL:Self=Self{x:0.,y:0.,w:1.,h:1.};

    pub fn sorted(a:(f32,f32),b:(f32,f32))->Self {
        Self{x:a.0.min(b.0),y:a.1.min(b.1),w:(b.0-a.0).abs(),h:(b.1-a.1).abs()}.clamp()
    }

    pub fn clamp(self)->Self {
        let (w,h)=(self.w.clamp(1e-6,1.),self.h.clamp(1e-6,1.));
        Self{x:self.x.clamp(0.,1.-w),y:self.y.clamp(0.,1.-h),w,h}
    }

    pub fn transform(self,op:Transform)->Self {
        let Self{x,y,w,h}=self;
        match op {
            Transform::Turn=>Self{x:1.-y-h,y:x,w:h,h:w},
            Transform::Horizontal=>Self{x:1.-x-w,..self},
            Transform::Vertical=>Self{y:1.-y-h,..self},
        }.clamp()
    }

    pub fn fit(self,aspect:f32,size:Size)->Self {
        if !(aspect>0. && aspect.is_finite()) {return self.clamp();}
        let r=aspect*size.1 as f32/size.0 as f32;
        let w=self.w.min(self.h*r);
        let h=self.h.min(self.w/r);
        Self{w,h,x:self.x+(self.w-w)/2.,y:self.y+(self.h-h)/2.}.clamp()
    }

    pub fn pixels(self,(w,h):Size)->(u32,u32,u32,u32) {
        let f=|v:f32,k:u32|(v*k as f32).round() as u32;
        let x=f(self.x,w).min(w-1);
        let y=f(self.y,h).min(h-1);
        (x,y,f(self.w,w).clamp(1,w-x),f(self.h,h).clamp(1,h-y))
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct Mask {
    pub area:Area,
    pub blur:bool,
    pub ellipse:bool,
    pub strength:u8,
}

impl Default for Mask {
    fn default()->Self {Self{area:Area{x:0.22,y:0.4,w:0.56,h:0.2},blur:false,ellipse:false,strength:50}}
}

pub(super) const BORDERS:[&str;8]=["없음","여백","둥근 모서리","선 테두리","이중 테두리","그림자","검은 거친 테두리","흰 거친 테두리"];
pub(super) const FILTERS:[(&str,[i16;6]);22]=[
    ("원본",[0;6]),("부드러운",[6,-12,-12,0,0,0]),("깨끗한",[9,5,-14,-8,0,0]),
    ("노을",[2,12,-10,20,0,0]),("따스한",[4,0,9,26,0,0]),("빛나는",[12,-8,10,0,0,0]),
    ("달빛",[3,-10,-18,-24,0,0]),("샴페인",[8,-5,-8,14,0,0]),("선명",[0,20,28,0,0,0]),
    ("단아함",[3,-6,-22,0,0,0]),("일상",[3,10,10,6,0,0]),("아련한",[7,-22,-20,-7,0,0]),
    ("달콤",[6,0,19,8,0,7]),("그레이",[0,0,-100,0,0,0]),("우아한",[3,8,-15,-12,0,5]),
    ("따뜻함",[2,-8,-8,35,0,0]),("화사",[10,8,16,0,0,4]),("솜사탕",[12,-20,-7,-10,0,12]),
    ("회상",[0,-12,-100,0,18,0]),("필름",[0,-8,-25,18,22,-8]),("가을날",[0,10,-14,34,12,0]),
    ("로맨틱",[6,-9,-6,8,0,10]),
];

#[derive(Clone,Debug,PartialEq)]
pub(super) struct Recipe {
    pub source:Size,
    pub turns:u8,
    pub flip_x:bool,
    pub flip_y:bool,
    pub crop:Area,
    pub size:Size,
    pub filter:usize,
    pub adjust:[i16;5],
    pub masks:Vec<Mask>,
    pub border:usize,
    pub color:u32,
    pub width:u32,
    pub radius:u32,
}

impl Recipe {
    pub fn new(source:Size)->Self {
        Self{source,turns:0,flip_x:false,flip_y:false,crop:Area::FULL,size:limited(source),filter:0,
            adjust:[0;5],masks:Vec::new(),border:0,color:0xffffff,width:12,radius:24}
    }

    pub fn transformed(&self)->Size {
        if self.turns%2==1 {(self.source.1,self.source.0)} else {self.source}
    }

    pub fn transform(&mut self,op:Transform) {
        self.crop=self.crop.transform(op);
        for v in &mut self.masks {v.area=v.area.transform(op);}
        match op {
            Transform::Turn=>{
                self.turns=(self.turns+1)%4;
                std::mem::swap(&mut self.flip_x,&mut self.flip_y);
                std::mem::swap(&mut self.size.0,&mut self.size.1);
            }
            Transform::Horizontal=>self.flip_x = !self.flip_x,
            Transform::Vertical=>self.flip_y = !self.flip_y,
        }
    }

    pub fn resize(&mut self,axis:usize,n:u32,aspect:Option<Size>) {
        let (w,h)=aspect.unwrap_or(self.size);
        let n=n.clamp(1,MAX_SIDE);
        let scaled=|a:u32,b:u32|if aspect.is_some() {(a as f64*n as f64/b as f64).round() as u32} else {a};
        self.size=limited(if axis==0 {(n,scaled(h,w))} else {(scaled(w,h),n)});
    }

    pub fn recrop(&mut self,area:Area) {
        let r=area.clamp();
        self.size=limited(((self.size.0 as f64*r.w as f64/self.crop.w as f64).round() as u32,
            (self.size.1 as f64*r.h as f64/self.crop.h as f64).round() as u32));
        self.crop=r;
    }
}
