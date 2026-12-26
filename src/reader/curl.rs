//! Cylindrical page curl for BookManager. Geometry and lighting follow
//! viewerPageCurlGeometry.js and viewerPageCurlRenderer.js. All units here are
//! book pixels. The only textures are the four already-rasterized pages.
use crate::Raster;
use rayon::prelude::*;
use std::{f32::consts::PI,ops::{Add,Sub,Mul},sync::OnceLock};

#[path="curl/resize.rs"]
mod resize;
#[path="curl/shadow.rs"]
mod shadow;
#[path="curl/surface.rs"]
mod surface;

pub const FLIP_MS:f32=600.;
pub const SLIDE_MS:f32=220.;
pub const FADE_MS:f32=260.;
pub const COMMIT_DISTANCE:f32=0.28;

#[inline]
fn unit(x:f32)->f32 {x.clamp(0.,1.)}

#[inline]
fn smooth(x:f32)->f32 {
    let t=unit(x);
    t*t*(3.-2.*t)
}

pub fn ease(t:f32)->f32 {
    let t=unit(t);
    if t<0.5 {2.*t*t} else {1.-2.*(1.-t)*(1.-t)}
}

// Match the original CSS timing functions. The input is elapsed time, so
// first invert the x component of the curve, then evaluate its y component.
fn bezier(t:f32,x1:f32,y1:f32,x2:f32,y2:f32)->f32 {
    if t<=0. {return 0.;}
    if t>=1. {return 1.;}
    let value=|u:f32,a:f32,b:f32| {
        let v=1.-u;
        u*(3.*v*(v*a+u*b)+u*u)
    };
    let (mut low,mut high)=(0.,1.);
    for _ in 0..19 {
        let u=(low+high)*0.5;
        if value(u,x1,x2)<t {low=u;} else {high=u;}
    }
    value((low+high)*0.5,y1,y2)
}

pub fn slide(t:f32)->f32 {bezier(t,0.22,1.,0.36,1.)}
pub fn fade(t:f32)->f32 {bezier(t,0.42,0.,0.58,1.)}

#[derive(Clone,Copy,Debug,Default)]
struct P {x:f32,y:f32}

fn p(x:f32,y:f32)->P {P{x,y}}

impl Add for P {
    type Output=P;
    fn add(self,v:P)->P {p(self.x+v.x,self.y+v.y)}
}
impl Sub for P {
    type Output=P;
    fn sub(self,v:P)->P {p(self.x-v.x,self.y-v.y)}
}
impl Mul<f32> for P {
    type Output=P;
    fn mul(self,k:f32)->P {p(self.x*k,self.y*k)}
}
impl P {
    fn dot(self,v:P)->f32 {self.x*v.x+self.y*v.y}
    fn length(self)->f32 {self.dot(self).sqrt()}
    fn normal(self,fallback:P)->P {
        let len=self.length();
        if len<1e-5 {fallback} else {self*(1./len)}
    }
    fn perp(self)->P {p(-self.y,self.x)}
    fn mix(self,b:P,t:f32)->P {self+(b-self)*t}
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Turn {
    pub progress:f32,
    pub left:bool,
    pub top:bool,
    /// Fraction of book height, independent of display scale.
    pub touch:f32,
}

impl Turn {
    pub fn key(progress:f32,left:bool)->Self {Self{progress,left,top:false,touch:0.86}}

    /// Only the image is stationary at these limits. Keep the original
    /// gesture for reversing, releasing and timing the turn.
    pub fn raster_pose(self, spread: bool) -> Self {
        if self.progress >= 1. || (spread && self.progress >= 0.98) {
            Self::key(1., false)
        } else if self.progress > 0.0001 {
            self
        } else {
            Self::key(0., false)
        }
    }
}

fn elevation(d:f32,arc:f32)->f32 {
    if arc<0.001 {return 0.;}
    arc/PI*(1.-(PI*unit(d/arc)).cos())
}

struct Fold {
    spread:bool,
    width:f32,
    height:f32,
    rect:[P;4],
    corner:P,
    mid:P,
    n:P,
    arc:f32,
    finish:f32,
    landing:f32,
    opacity:f32,
    light:f32,
    join:f32,
    shade_origin:P,
    shade_axis:P,
}

impl Fold {
    fn new(width:f32,height:f32,turn:Turn,spread:bool)->Self {
        let progress=unit(turn.progress);
        let t=if spread {unit((progress-0.82)/0.16)}else{0.};
        let smoother=unit(t*t*t*(t*(t*6.-15.)+10.));
        let finish=smoother*smoother;
        let geom=unit(1.-(1.-progress)*(1.-smoother).powi(4));
        let landing=if spread {1.-(1.-smooth((progress-0.82)/0.18))*(1.-finish)}else{0.};
        let opacity=smooth(progress/0.12)*(1.-landing.max(smooth((progress-0.86)/0.14)));
        let side=if turn.left {-1.}else{1.};
        let hinge=if turn.top {1.}else{-1.};
        let x0=if spread && !turn.left {width}else{0.};
        let corner=p(if turn.left {0.}else{x0+width},if turn.top {0.}else{height});
        let rect=[p(x0,0.),p(x0+width,0.),p(x0+width,height),p(x0,height)];
        let envelope=(PI*geom).sin().max(0.);
        let dx=-side*width*2.*geom;
        let max_dy=(height*0.28).min(dx.abs()*0.55);
        let dy=((unit(turn.touch)*height-corner.y)*smooth(geom*6.)*envelope).clamp(-max_dy,max_dy);
        let delta=p(dx,dy);
        let d=delta.length().max(0.001);
        let arc=(width*0.28).min(d*0.82)*envelope.powf(0.65);
        let projected=2.*arc*0.8*0.3/PI;
        let plane=(d*d-projected*projected).max(0.).sqrt();
        let sign=if dx*hinge>=0. {1.}else{-1.};
        let n=(delta*plane-delta.perp()*(sign*projected))*(1./(d*d));
        let mid=corner+n*((plane+arc)*0.5);
        let light=smooth(arc/PI/(width*0.02).clamp(7.,14.))*(1.-landing);
        let radius=arc/PI;
        let overlap=if radius>0.001 {
            radius*unit(1.-(0.75/radius).min(1.-(PI/4.).cos())).acos()
        } else {0.};
        let mut f=Self{spread,width,height,rect,corner,mid,n,arc,finish,landing,opacity,light,
            join:(arc*0.5-overlap).max(0.),shade_origin:mid,shade_axis:n};
        let (a,b)=f.intersections(arc*0.5).unwrap_or((mid,mid+n.perp()));
        let origin=f.map(a,landing);
        let tangent=(f.map(b,landing)-origin).normal(n.perp());
        let sign=if (a.y-b.y)*n.x+(b.x-a.x)*n.y<0. {-1.}else{1.};
        f.shade_origin=origin;
        f.shade_axis=tangent.perp()*(sign/(arc*0.45*(1.-landing)).max(1.));
        f
    }

    #[inline]
    fn depth(&self,v:P)->f32 {(self.mid-v).dot(self.n)}

    fn intersections(&self,depth:f32)->Option<(P,P)> {
        let mut pts=vec![];
        for i in 0..4 {
            let a=self.rect[i];
            let b=self.rect[(i+1)%4];
            let da=self.depth(a)-depth;
            let db=self.depth(b)-depth;
            if da.abs()<0.0001 {pts.push(a);}
            if da*db<0. {pts.push(a.mix(b,da/(da-db)));}
        }
        let mut best=None;
        let mut dist=0.0001;
        for (i,&a) in pts.iter().enumerate() {
            for &b in &pts[i+1..] {
                let d=(a-b).length();
                if d>dist {
                    dist=d;
                    best=Some(if (self.corner-a).length()>=(self.corner-b).length() {(a,b)}else{(b,a)});
                }
            }
        }
        best
    }

    fn map(&self,source:P,landing:f32)->P {
        let arc=self.arc*0.8;
        let depth=(self.depth(source)-self.arc*0.1).max(0.);
        let projected=if depth<arc {-arc/PI*(PI*depth/arc).sin()}else{depth-arc};
        let elevation=elevation(depth,arc);
        let tangent=self.n.perp();
        let sign=if (self.corner.y==0.)==(self.n.x>=0.) {1.}else{-1.};
        let curved=source+self.n*(depth+projected)+tangent*(elevation*sign*0.3);
        if landing<=0. {return curved;}
        let mut v=curved.mix(p(2.*self.width-source.x,source.y),landing);
        if landing<1. {
            let t=p(tangent.x*(1.-2.*landing),tangent.y).normal(tangent);
            v=v+(t-tangent)*((curved-source).dot(tangent)*(1.-landing));
        }
        v
    }

    fn front(&self,source:P)->P {
        let k=if self.join>0. {smooth(self.depth(source)/self.join)}else{0.};
        self.map(source,self.landing*k)
    }

    fn light_at(&self,v:P)->f32 {(v-self.shade_origin).dot(self.shade_axis)}
}

fn parallel<F:FnOnce()->R+Send,R:Send>(f:F)->R {
    static POOL:OnceLock<rayon::ThreadPool>=OnceLock::new();
    POOL.get_or_init(|| {
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
        let pool = rayon::ThreadPoolBuilder::new().num_threads(workers).thread_name(|i| format!("paper-{i}"));
        #[cfg(target_os = "macos")]
        let pool = pool.start_handler(|_| {
            // SAFETY: This only sets the calling page worker's scheduling
            // class. If unavailable, the worker keeps the system default.
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
        });
        pool.build().unwrap()
    }).install(f)
}

pub use surface::{Book,Leaf};
