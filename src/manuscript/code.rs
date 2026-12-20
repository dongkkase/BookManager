use super::*;
use crate::writer::css::{Code,Color,Problem};

impl Manuscript {
    pub fn markup(&mut self,source:Rope,code:Code,w:&mut Window,cx:&mut Context<Self>) {
        self.code=None;
        self.load(source,0..0,w,cx);
        self.code=Some(code);
        self.locked=true;
    }

    pub fn stylesheet(cx:&mut Context<Self>)->Self {
        Self{code:Some(Code::default()),..Self::new(Rope::new(),false,false,cx)}
    }

    pub fn css_error(&self)->Option<Problem> {self.code.as_ref()?.error}

    pub(super) fn parse_code(&mut self) {
        if self.code.is_none() {return;}
        let text=self.text();
        let code=if text.len_utf16_cu()<=100000 {Code::inspect(&text.to_string())}
            else {Code{error:Some(Problem{resource:false,offset:0}),..Code::default()}};
        if let Some(problem)=code.error {
            let start=problem.offset;
            let end=self.doc.step(start,true,false);
            self.issues=Rc::new(std::iter::once(start..end).collect());
        }
        self.code=Some(code);
    }

    pub(super) fn code_runs(&self,span:Range<usize>,mut run:TextRun)->Vec<TextRun> {
        let Some(code)=&self.code else {return vec![run];};
        run.font.family=if cfg!(windows) {"Consolas"} else {"Menlo"}.into();
        if span.is_empty() {return vec![run];}
        let at=self.head();
        let pair=code.pairs.iter().find(|&&(a,b)|a==at || b==at)
            .or_else(||code.pairs.iter().find(|&&(a,b)|a+1==at || b+1==at));
        let start=code.styles.partition_point(|(r,_)|r.end<=span.start);
        let mut cursor=span.start;
        let mut runs=vec![];
        let mut add=|left:usize,right:usize,style:Option<Color>|{
            if right<=left {return;}
            let mut part=run.clone();
            part.len=right-left;
            if let Some(kind)=style {
                let (day,night)=match kind {
                    Color::Property=>(0x845123,0xffbd81),
                    Color::String=>(0x176641,0x90d8a7),
                    Color::Rule=>(0x873d93,0xef99ff),
                    Color::Comment=>(0x717b79,0xa5b7ae),
                    Color::Value=>(0x175cb8,0x8ec0ff),
                    Color::Name=>(0x87425a,0xffa3bb),
                };
                part.color=rgb(if self.dark {night} else {day}).into();
            }
            if pair.is_some_and(|&(a,b)|(left..right).contains(&a) || (left..right).contains(&b)) {
                part.background_color=Some(rgb(if self.dark {0x404f39} else {0xdcf4c0}).into());
            }
            runs.push(part);
        };
        for (r,color) in &code.styles[start..] {
            if r.start>=span.end {break;}
            add(cursor,r.start,None);
            add(cursor.max(r.start),r.end.min(span.end),Some(*color));
            cursor=r.end;
        }
        add(cursor,span.end,None);
        runs
    }
}
