//! Trackpad gestures cannot turn a chapter after reaching a boundary in
//! the same gesture. Reversing direction or pausing starts a new gesture.
use std::time::{Duration,Instant};

#[derive(Default)]
pub(crate) struct Gesture {
    last:Option<Instant>,
    direction:bool,
    distance:f32,
    locked:bool,
}

impl Gesture {
    fn input(&mut self,delta:f32,now:Instant)->bool {
        if !delta.is_finite() || delta==0. {return false;}
        let down=delta.is_sign_positive();
        if down!=self.direction || self.last.is_none_or(|time|now.saturating_duration_since(time)>Duration::from_millis(220)) {
            self.distance=0.;
            self.locked=false;
        }
        self.direction=down;
        self.last=Some(now);
        self.distance+=delta.abs();
        true
    }

    pub fn turn(&mut self,delta:f32,boundary:bool,now:Instant)->bool {
        if !self.input(delta,now) {return false;}
        self.locked|= !boundary;
        if self.locked || self.distance<64. {return false;}
        self.locked=true;
        true
    }

    pub fn zoom(&mut self,delta:f32,current:f32,minimum:f32,now:Instant)->f32 {
        if !self.input(delta,now) {return current;}
        let steps=(self.distance/40.).floor().min(4.);
        self.distance%=40.;
        if steps==0. {return current;}
        (current-delta.signum()*steps*5.).round().clamp(minimum,200.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninterrupted_motion_stops_at_edges_reversal_and_new_gestures_can_turn() {
        let mut g=Gesture::default();
        let t=Instant::now();
        let at=|millis|t+Duration::from_millis(millis);
        assert!(!g.turn(100.,false,t));
        assert!(!g.turn(100.,true,at(220)));
        assert!(!g.turn(100.,true,at(400)));
        assert!(!g.turn(30.,true,at(621)));
        assert!(!g.turn(33.,true,at(662)));
        assert!(g.turn(1.,true,at(682)));
        assert!(!g.turn(150.,true,at(710)));
        assert!(g.turn(-90.,true,at(750)));
        assert!(!g.turn(f32::INFINITY,true,at(1200)));
    }

    #[test]
    fn zoom_accumulates_small_gestures_resets_direction_and_clamps() {
        let mut g=Gesture::default();
        let t=Instant::now();
        assert_eq!(g.zoom(35.,100.,50.,t),100.);
        assert_eq!(g.zoom(6.,100.,50.,t),95.);
        assert_eq!(g.zoom(900.,95.,50.,t),75.);
        assert_eq!(g.zoom(-30.,75.,50.,t),75.);
        assert_eq!(g.zoom(-10.,75.,50.,t+Duration::from_millis(221)),75.);
        assert_eq!(g.zoom(-40.,199.,50.,t),200.);
        assert_eq!(g.zoom(120.,55.,50.,t),50.);
        assert_eq!(g.zoom(120.,18.,5.,t),5.);
    }
}
