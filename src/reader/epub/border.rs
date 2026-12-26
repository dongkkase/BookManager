//! Resolve a border's width, visibility and colour independently in cascade
//! order. A later style can reveal a width set before "none" and vice versa.
use super::{Border,BorderLine,color,edges,side};

pub(super) struct Edges {
    rules:[Border;4],
    ink:u32,
    tint:bool,
}

fn line(s:&str)->Option<BorderLine> {
    match s {
        "hidden"|"none"=>Some(BorderLine::Hidden),
        "double"=>Some(BorderLine::Double),
        "dashed"=>Some(BorderLine::Dashed),
        "dotted"=>Some(BorderLine::Dotted),
        "solid"|"groove"|"ridge"|"inset"|"outset"=>Some(BorderLine::Solid),
        _=>None,
    }
}

fn width(s:&str,len:&impl Fn(&str)->Option<f32>)->Option<f32> {
    match s {
        "thin"=>Some(1.),"medium"=>Some(3.),"thick"=>Some(5.),
        _=>len(s).filter(|x|*x>=0.).map(|x|if x>0. {x.floor().max(1.)}else{0.}),
    }
}

fn tokens(raw:&str)->impl Iterator<Item=&str> {
    let mut depth=0;
    raw.split(move |c:char|{
        if c=='(' {depth+=1;}
        if c==')' && depth>0 {depth-=1;}
        depth==0 && c.is_ascii_whitespace()
    }).filter(|t|!t.is_empty())
}

impl Edges {
    pub(super) fn new(initial:[Border;4],ink:u32,tint:bool)->Self {
        let rules=initial.map(|b|if b.width>0. {b}else{Border{width:3.,ink,..Border::default()}});
        Self{rules,ink,tint}
    }

    fn paint(&self,v:&str)->Option<u32> {
        match v {
            "transparent"=>Some(0x1000000),
            "currentcolor"=>Some(self.ink),
            _=>color(v).map(|ink|if self.tint {self.ink}else{ink}),
        }
    }

    pub(super) fn apply(&mut self,key:&str,v:&str,len:&impl Fn(&str)->Option<f32>) {
        let name=key.strip_prefix("border-").unwrap_or("");
        let (edge,kind)=if name.is_empty() || side(name).is_some() {
            (side(name),"")
        } else if let Some((edge,kind))=name.rsplit_once('-') {
            let Some(i)=side(edge) else {return;};
            (Some(i),kind)
        } else {(None,name)};
        if kind.is_empty() {
            let mut rule=Border{width:3.,ink:self.ink,..Border::default()};
            for entry in tokens(v).take(4) {
                // A hash can directly follow a dimension, as in 1px#888.
                let (token,hash)=entry.split_at(entry.find('#').unwrap_or(entry.len()));
                if let Some(w)=width(token,len) {rule.width=w;}
                if let Some(value)=line(token) {rule.line=value;}
                if let Some(ink)=self.paint(if hash.is_empty(){token}else{hash}) {rule.ink=ink;}
            }
            if let Some(i)=edge {self.rules[i]=rule;}else{self.rules=[rule;4];}
            return;
        }
        if !matches!(kind,"width"|"style"|"color") {return;}
        let parts=tokens(v).take(5).collect::<Vec<_>>();
        if edge.is_some() && parts.len()!=1 {return;}
        let Some(values)=edges(&parts) else {return;};
        let mut rules=self.rules;
        for (i,token) in values.into_iter().enumerate() {
            if edge.is_some_and(|target|i!=target) {continue;}
            match kind {
                "width"=>if let Some(w)=width(token,len) {rules[i].width=w;}else{return;},
                "style"=>if let Some(value)=line(token) {rules[i].line=value;}else{return;},
                _=>if let Some(ink)=self.paint(token) {rules[i].ink=ink;}else{return;},
            }
        }
        self.rules=rules;
    }

    pub(super) fn finish(self)->[Border;4] {
        self.rules.map(|b|if b.line==BorderLine::Hidden {Border::default()}else{b})
    }
}
