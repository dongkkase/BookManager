use super::*;
use crate::style::mix;

pub(super) fn long(k:Key)->bool {matches!(k,"summary"|"notes"|"review")}

pub(super) fn label_width(width:f32)->f32 {(width*0.077).clamp(94.,146.)}

fn rows(s:&str,width:f32)->usize {
    let count=((width*0.34-90.)/11.).max(12.) as usize;
    s.split('\n').map(|line|line.chars().count().div_ceil(count).max(1)).sum::<usize>().clamp(3,9)
}

impl Desk {
    fn metadata_tokens(&self,file:&Source,k:Key,id:usize,bulk:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let values=lookup::chips(file,k,bulk);
        let pair=lookup::pairs(file,k);
        let mut chips=row().flex_wrap().min_w_0().gap(px(4.)).p(px(5.)).min_h(px(36.)).w_full()
            .bg(rgb(if bulk {mix(c.card,c.accent,0.045)} else {c.card})).rounded(px(7.)).border_1().border_color(rgb(c.edge));
        for (j,v) in values.iter().take(80).enumerate() {
            let pill=row().px(px(7.)).h(px(23.)).gap(px(5.)).max_w_full().rounded(px(6.)).bg(rgb(c.tint))
                .child(line(v.clone(),11.5,580.,c.accent)).child(icon("X",11.,c.accent));
            let tag=v.clone();
            chips=chips.child(button(pill,("metadata-chip",id*100+j),c,cx,move |s,w,cx|{
                s.flush_metadata(cx);
                let q=&mut s.work.queues[2];
                if let Some(file)=q.active.and_then(|i|q.files.get_mut(i)) {
                    rules::toggle(file.values_mut(bulk),k,&tag,pair);
                }
                s.focus.focus(w,cx);
            }));
        }
        if values.len()>80 {chips=chips.child(label(format!("+{}",values.len()-80),11.5,580.,c.muted));}
        let plus=center().h(px(23.)).px(px(6.)).rounded(px(5.)).child(icon("Plus",13.,c.accent))
            .when(values.is_empty(),|e|e.child(label("추가",11.5,560.,c.muted)));
        chips.child(button(plus,("metadata-show-tags",id),c,cx,move |s,w,cx|s.metadata_picker(k,bulk,w,cx)))
    }

    fn metadata_input(&self,file:&Source,k:Key,id:usize,bulk:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let state=&self.work.metadata;
        let value=get(file.values(bulk),k);
        let active=state.editing.as_ref().filter(|e|e.bulk==bulk && e.key==k);
        let lines=active.map(|v|v.rows).unwrap_or_else(||if long(k) {rows(value,self.width)} else {1});
        let height=if lines>1 {lines as f32*20.+16.} else {36.};
        let mut field=row().gap(px(3.)).px(px(8.)).h(px(height)).w_full().rounded(px(7.))
            .bg(rgb(if bulk {mix(c.card,c.accent,0.045)} else {c.card})).border_1()
            .border_color(rgb(if active.is_some() {c.accent} else {c.edge}));
        let input=div().min_w_0().flex_1().overflow_hidden();
        if active.is_some() {
            field=field.child(input.child(state.field.clone()));
        } else {
            let text=if lines==1 {line(value.to_string(),13.,500.,c.ink)}
                else {div().text_size(px(13.)).line_height(px(20.)).text_color(rgb(c.ink)).child(value.to_string())};
            field=field.child(input.h(px(height-16.)).child(text));
        }
        if rules::numeric(file.media(),k) {
            for (j,up) in [false,true].into_iter().enumerate() {
                field=field.child(button(center().size(px(22.)).rounded(px(5.)).flex_none().bg(rgb(c.soft))
                    .child(icon(if up {"Plus"} else {"Minus"},12.,c.muted)),("meta-number",id*2+j),c,cx,
                    move |s,w,cx|s.metadata_step(k,bulk,up,w,cx)));
            }
        } else if lookup::options(k) {
            field=field.child(button(center().size(px(23.)).rounded(px(4.)).child(icon("ChevronDown",14.,c.muted)),
                ("meta-pick",id),c,cx,move |s,w,cx|s.metadata_picker(k,bulk,w,cx)));
        }
        if active.is_some() {return field;}
        div().w_full().child(crate::style::click(field,("meta-edit",id),cx,move |s,w,cx|{
            s.edit_metadata(k,bulk,if lines>1 {lines.max(4)} else {lines},w,cx);
        }))
    }

    fn metadata_field(&self,file:&Source,k:Key,i:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let multi=lookup::multi(k);
        let pair=lookup::pairs(file,k);
        let name=crate::interface::tr(if pair {"장르 / 태그"} else {file.media().label(k)});
        let dirty=get(&file.fields,k)!=get(&file.meta.as_ref().unwrap().saved,k);
        let auto=matches!(k,"title"|"volume"|"number"|"page_count");
        let label_box=row().w(px(label_width(self.width))).flex_none().gap(px(3.)).justify_end()
            .when(auto,|n|n.child(button(center().size(px(21.)).rounded(px(5.)).child(icon("Sparkles",13.,c.accent)),
                ("meta-auto",i),c,cx,move |s,w,cx|s.metadata_action(Action::Infer(k),w,cx))))
            .child(div().text_size(px(12.)).line_height(px(16.)).text_right()
                .text_color(rgb(if dirty {c.accent} else {c.muted})).child(name));
        let mut controls=row().gap(px(2.)).flex_none().w(px(54.));
        for (j,right) in [true,false].into_iter().enumerate() {
            controls=controls.child(button(center().size(px(26.)).rounded(px(6.)).border_1().border_color(rgb(c.line))
                .bg(rgb(c.panel)).child(icon(if right {"ArrowRight"} else {"ArrowLeft"},14.,c.accent)),
                ("meta-copy",i*2+j),c,cx,move |s,w,cx|s.metadata_copy(k,right,w,cx)));
        }
        let column=|bulk| {
            let id=i*2+usize::from(bulk);
            let cell=if multi {self.metadata_tokens(file,k,id,bulk,cx)} else {self.metadata_input(file,k,id,bulk,cx)};
            col().flex_1().min_w_0().child(cell)
        };
        let mut field=row().w_full().flex_none().gap(px(7.)).child(label_box).child(column(false)).child(controls).child(column(true));
        if multi {
            field=col().w_full().gap(px(5.)).flex_none().child(field)
                .child(row().w_full().justify_end().child(button(outline(c).h(px(25.)).child(icon("Files",12.,c.muted))
                    .child(label(crate::interface::translated!("{}만 시리즈에 적용", name),11.5,600.,c.muted)),("meta-all",i),c,cx,
                    move |s,w,cx|s.metadata_action(Action::Field(k),w,cx))));
        }
        field
    }

    pub(super) fn metadata_fields(&self,file:&Source,cx:&Context<Self>)->Div {
        let state=&self.work.metadata;
        let c=self.c;
        let mut scroll=col().id("metadata-fields").overflow_y_scroll().track_scroll(&state.scroll).size_full().px(px(15.));
        for (j,&(name,keys)) in file.media().sections().iter().enumerate() {
            let mut group=col().w_full().flex_none().gap(px(9.)).py(px(13.));
            if j!=0 {
                group=group.border_t_1().border_color(rgb(c.line)).child(label(name,13.,680.,c.ink).mb(px(3.)));
            }
            if j==0 && matches!(file.media(),Media::Book|Media::Text|Media::Audio) {
                group=group.child(self.artwork_row(file,cx));
            }
            for (i,&k) in keys.iter().enumerate() {
                if k=="tags" && lookup::pairs(file,k) {continue;}
                group=group.child(self.metadata_field(file,k,j*100+i,cx));
            }
            scroll=scroll.child(group);
        }
        if file.media()==Media::Audio {
            let mut tech=col().w_full().flex_none().py(px(13.)).gap(px(8.)).border_t_1().border_color(rgb(c.line))
                .child(label("파일 정보 · 읽기 전용",13.,650.,c.ink));
            for &k in tags::TECH {
                let raw=get(&file.fields,k);
                if raw.is_empty() {continue;}
                let value=match k {
                    "duration_seconds"=>{
                        let sec=raw.parse::<f64>().unwrap_or(0.).round() as u64;
                        format!("{}:{:02}:{:02}",sec/3600,(sec/60)%60,sec%60)
                    }
                    "bitrate"=>format!("{raw} kbps"),
                    "sample_rate"=>format!("{raw} Hz"),
                    _=>raw.to_string(),
                };
                tech=tech.child(row().gap(px(9.)).w_full()
                    .child(label(file.media().label(k),12.,560.,c.muted).w(px(fields::label_width(self.width))).text_right())
                    .child(line(value,12.5,550.,c.ink)));
            }
            scroll=scroll.child(tech);
        }
        div().w_full().min_h_0().flex_1().bg(rgb(c.card)).child(scroll)
    }
}
