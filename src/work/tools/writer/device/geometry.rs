//! Offsets on the canvas are display pixels. Text scroll and layout stay
//! in CSS pixels, independent of the scale applied by the GPUI surface.
#[derive(Clone,Copy,Default,Debug)]
pub(super) struct Position {
    pub pan:[f32;2],
    pub top:f32,
}

#[derive(Clone,Copy,Debug)]
pub(super) struct Camera {
    pub space:[f32;2],
    pub size:[f32;2],
    pub overflow:[f32;2],
    pub start:[f32;2],
    pub scale:f32,
    pub limit:f32,
}

pub(super) fn dimension(raw:&str,previous:u16)->u16 {
    raw.trim().parse::<f64>().ok().filter(|v|v.is_finite())
        .map_or(previous,|v|v.round().clamp(240.,3840.) as u16)
}

impl Camera {
    pub fn canvas(space: [f32; 2], viewport: [u16; 2], height: f32, zoom: Option<f32>) -> Self {
        let initial = Self::new(space, viewport, height, zoom);
        if initial.overflow == [0., 0.] { return initial; }

        // Each scrollbar reduces the space on the other axis. The first one can
        // make a previously fitting edge scrollable too.
        let [width, screen] = initial.size;
        let vertical = initial.overflow[1] > 0.;
        let horizontal = width > space[0] - if vertical { 10. } else { 0. };
        let h = space[1] - if horizontal { 10. } else { 0. };
        let w = space[0] - if screen > h { 10. } else { 0. };
        Self::new([w, h], viewport, height, zoom)
    }

    pub fn thumb(self, index: usize, p: Position, padding: f32) -> Option<(f32, f32)> {
        let overflow = self.overflow[index];
        if overflow <= 0. { return None; }
        let track = self.space[index] + 2. * padding;
        let length = (track * track / (track + overflow)).max(12.).min(track);
        Some(((track - length) * p.pan[index] / overflow - padding, length))
    }

    pub fn new(space:[f32;2],viewport:[u16;2],height:f32,zoom:Option<f32>)->Self {
        let [width,screen]=viewport.map(f32::from);
        let space=space.map(|v|v.max(1.));
        let fit=(space[0]/width).min(space[1]/screen).min(1.);
        let scale=zoom.map_or(fit,|z|z.clamp(5.,200.)/100.);
        let size=[width*scale,screen*scale];
        let delta=[space[0]-size[0],space[1]-size[1]].map(|v|if zoom.is_none() {v.max(0.)} else {v});
        Self{space,size,overflow:delta.map(|d|(-d).max(0.)),start:[delta[0].max(0.)/2.,0.],scale,limit:(height-screen).max(0.)}
    }

    pub fn clamp(self,p:&mut Position) {
        for (v,max) in p.pan.iter_mut().zip(self.overflow) {*v=v.clamp(0.,max);}
        p.top=p.top.clamp(0.,self.limit);
    }

    pub fn enter(self,p:&mut Position,forward:bool) {
        p.top=if forward {0.} else {self.limit};
        p.pan=[0.,if forward {0.} else {self.overflow[1]}];
    }

    pub fn edge(self,p:Position,forward:bool)->bool {
        if forward {p.top+0.01>=self.limit && p.pan[1]+0.01>=self.overflow[1]}
        else {p.top<=0.01 && p.pan[1]<=0.01}
    }

    pub fn origin(self,p:Position)->[f32;2] {
        [self.start[0]-p.pan[0],self.start[1]-p.pan[1]]
    }

    pub fn inside(self,p:Position,at:[f32;2])->bool {
        let [x,y]=self.origin(p);
        (x..=x+self.size[0]).contains(&at[0]) && (y..=y+self.size[1]).contains(&at[1])
    }

    pub fn point(self, p: Position, at: Option<[f32; 2]>) -> [f32; 2] {
        let pointer = at.unwrap_or_else(|| self.space.map(|d| d / 2.));
        let old = self.origin(p);
        std::array::from_fn(|i| (pointer[i] - old[i]).clamp(0., self.size[i]) / self.scale)
    }

    pub fn rescale(self, p: &mut Position, next: Self, anchor: [f32; 2]) {
        let origin = self.origin(*p);
        for i in 0..2 {
            let desired = next.start[i] - origin[i] + anchor[i] * (next.scale - self.scale);
            p.pan[i] = desired.clamp(0., next.overflow[i]);
            if i == 1 { p.top += (desired - p.pan[i]) / next.scale; }
        }
        next.clamp(p);
    }

    pub fn scroll(self,p:&mut Position,mut dy:f32,inside:bool) {
        if !inside {
            let y=p.pan[1];
            p.pan[1]=(y+dy).clamp(0.,self.overflow[1]);
            dy-=p.pan[1]-y;
        }
        let top=p.top;
        p.top=(top+dy/self.scale).clamp(0.,self.limit);
        if inside {
            p.pan[1]+=dy-(p.top-top)*self.scale;
            self.clamp(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_reserves_scrollbars_and_pans_across_the_padded_canvas() {
        let canvas = Camera::canvas([738., 111.], [666, 376], 376., Some(50.));
        assert_eq!(canvas.space, [728., 111.]);
        assert_eq!(canvas.start, [197.5, 0.]);
        assert_eq!(canvas.overflow, [0., 77.]);
        let mut pos = Position::default();
        assert!(canvas.thumb(0, pos, 12.).is_none());
        let (start, length) = canvas.thumb(1, pos, 12.).unwrap();
        assert_eq!(start, -12.);
        assert!((length - 85.97).abs() < 0.01);
        canvas.enter(&mut pos, false);
        let (end, _) = canvas.thumb(1, pos, 12.).unwrap();
        assert_eq!(end + length, 123.);
        let tight = Camera::canvas([335., 111.], [666, 376], 376., Some(50.));
        assert_eq!(tight.overflow, [8., 87.]);
        assert_eq!(Camera::canvas([335., 111.], [666, 376], 376., None).overflow, [0., 0.]);
    }

    #[test]
    fn zoom_preserves_the_caret_even_when_the_pointer_is_in_blank_space() {
        let view = [768, 1024];
        let fit = Camera::canvas([738., 291.], view, 1024., None);
        let wide = Camera::canvas([738., 291.], view, 1024., Some(200.));
        let mut pos = Position::default();
        fit.rescale(&mut pos, wide, [384., 188.21875]);
        assert!((pos.pan[0] - 399.).abs() < 1.);
        assert!((pos.pan[1] - 322.).abs() < 1.);
        assert_eq!(pos.top, 0.);
        pos = Position::default();
        fit.rescale(&mut pos, wide, [115., 214.]);
        assert_eq!(pos.pan[0], 0.);
        assert!((pos.pan[1] - 367.).abs() < 1.);
    }

    #[test]
    fn responsive_bounds_fit_and_two_distinct_scroll_regions() {
        assert_eq!(["","0","826.7","7000","NaN","-2","-inf"].map(|v|dimension(v,961)),[961,240,827,3840,961,240,961]);
        let landscape = Camera::new([1194., 637.], [667, 375], 375., None);
        assert_eq!(landscape.origin(Position::default()), [263.5, 0.]);
        let view=[768,1024];
        let fit=Camera::new([768.,512.],view,2024.,None);
        let mut p=Position::default();
        assert_eq!(fit.scale,0.5);
        assert_eq!(fit.overflow,[0.,0.]);
        fit.scroll(&mut p,120.,false);
        assert_eq!(p.top,240.);
        let wide=Camera::new(fit.space,view,2024.,Some(100.));
        let center = fit.point(p, None);
        fit.rescale(&mut p, wide, center);
        assert_eq!(p.top+p.pan[1]+256.,240.+512.);
        wide.scroll(&mut p,800.,true);
        assert_eq!(p.top,1000.);
        assert!(!wide.edge(p,true));
        wide.scroll(&mut p,500.,false);
        assert!(wide.edge(p,true));
        wide.enter(&mut p,true);
        assert!(wide.edge(p,false));
        wide.enter(&mut p,false);
        assert!(wide.edge(p,true));
        wide.scroll(&mut p,-800.,false);
        assert_eq!(p.pan[1],0.);
        assert_eq!(p.top,712.);
    }
}
