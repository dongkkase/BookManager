use super::*;
use super::recipe::{FILTERS,BORDERS};
use pointer::Anchor;

fn choice(id:usize,text:impl crate::interface::Caption,on:bool,action:Action,c:Colors,cx:&Context<Desk>)->Stateful<Div> {
    let node=label(text,12.,if on {670.} else {550.},if on {c.accent} else {c.muted}).flex_none()
        .py(px(7.)).px(px(10.)).rounded(px(7.)).bg(rgb(if on {c.tint} else {c.panel}));
    button(node,("edit-option",id),c,cx,move |s,w,cx|s.image_action(action,w,cx))
}

fn heading(text:impl crate::interface::Caption,c:Colors)->Div {
    label(text,13.,670.,c.ink).mt(px(4.))
}

fn slider(name:&str,i:usize,value:i16,range:(i16,i16),c:Colors,cx:&Context<Desk>)->Div {
    let (min,max)=range;
    let portion=(value-min) as f32/(max-min) as f32;
    let anchor=Anchor::default();
    let cell=anchor.clone();
    let track=div().w_full().h(px(24.)).relative().cursor_pointer()
        .child(canvas(move |bounds,_,_|cell.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full())
        .child(div().absolute().top(px(10.)).w_full().h(px(4.)).rounded_full().bg(rgb(c.edge)))
        .child(div().absolute().top(px(10.)).w(relative(portion)).h(px(4.)).rounded_full().bg(rgb(c.accent)))
        .child(div().absolute().top(px(5.)).left(relative(portion)).ml(px(-7.)).size(px(14.)).rounded_full()
            .border_2().border_color(rgb(c.accent)).bg(rgb(c.card)))
        .on_mouse_down(MouseButton::Left,cx.listener(move |s,e:&MouseDownEvent,w,cx|s.image_press(&anchor,e.position,Some((i,min,max)),w,cx)));
    let label_row=row().w_full().child(label(name.to_string(),12.,590.,c.ink)).child(grow())
        .child(button(square("Minus",c).size(px(22.)),("edit-minus",i),c,cx,move |s,w,cx|s.image_action(Action::Tune(i,(value-1).max(min)),w,cx)))
        .child(label(value.to_string(),12.,620.,c.accent).w(px(42.)).text_center())
        .child(button(square("Plus",c).size(px(22.)),("edit-plus",i),c,cx,move |s,w,cx|s.image_action(Action::Tune(i,(value+1).min(max)),w,cx)));
    col().w_full().flex_none().child(label_row).child(track)
}

impl Editor {
    fn options(&self,c:Colors,cx:&Context<Desk>)->Div {
        let mut body=col().w_full().py(px(14.)).px(px(17.)).gap(px(11.));
        let r=&self.recipe;
        let (width,height)=self.source.dimensions();
        match self.page {
            Page::Size=>{
                body=body.child(heading("크기 조절",c))
                    .child(label(crate::interface::translated!("원본 크기  {} × {} px", width, height),12.,540.,c.muted));
                for (i,name) in ["가로","세로"].into_iter().enumerate() {
                    body=body.child(row().w_full().gap(px(10.)).child(label(name,12.,570.,c.ink).w(px(40.)))
                        .child(outline(c).h(px(34.)).flex_1().min_w_0().child(self.fields[i].clone())).child(label("px",12.,560.,c.muted)));
                }
                body=body.child(choice(10,if self.locked {"✓ 비율 유지"} else {"비율 유지"},self.locked,Action::Lock,c,cx))
                    .child(heading("회전과 뒤집기",c))
                    .child(button(outline(c).child(icon("RotateCw",15.,c.accent)).child(label("오른쪽 90° 회전",12.,600.,c.ink)),
                        "image-turn",c,cx,|s,w,cx|s.image_action(Action::Transform(Transform::Turn),w,cx)))
                    .child(row().gap(px(6.))
                        .child(choice(11,"좌우 반전",r.flip_x,Action::Transform(Transform::Horizontal),c,cx))
                        .child(choice(12,"상하 반전",r.flip_y,Action::Transform(Transform::Vertical),c,cx)));
            }
            Page::Crop=>{
                let mut ratios=row().w_full().gap(px(6.)).flex_wrap();
                for (i,label) in ["원본","자유","1:1","4:3","3:2","16:8","2:3","3:4"].into_iter().enumerate() {
                    ratios=ratios.child(choice(20+i,label,self.ratio==i,Action::Ratio(i),c,cx));
                }
                body=body.child(heading("자르기",c)).child(ratios)
                    .child(label("그림 위를 드래그해 영역을 지정하세요. 모서리로 크기를 조절하고 안쪽을 끌어 이동합니다.",12.,530.,c.muted))
                    .child(choice(28,"전체 선택",false,Action::Full,c,cx));
                let (_,_,a,b)=r.crop.pixels(r.transformed());
                body=body.child(label(crate::interface::translated!("선택 영역  {} × {} px", a, b),12.,570.,c.muted))
                    .child(row().gap(px(6.)).flex_wrap()
                        .child(choice(29,"90° 회전",false,Action::Transform(Transform::Turn),c,cx))
                        .child(choice(30,"좌우 반전",r.flip_x,Action::Transform(Transform::Horizontal),c,cx))
                        .child(choice(31,"상하 반전",r.flip_y,Action::Transform(Transform::Vertical),c,cx)));
            }
            Page::Effects=>{
                body=body.child(row().gap(px(6.)).child(choice(40,"필터",!self.adjustments,Action::Adjust(false),c,cx))
                    .child(choice(41,"세부 조정",self.adjustments,Action::Adjust(true),c,cx)));
                if self.adjustments {
                    for (i,title) in ["밝기","대비","채도","색온도","비네트"].into_iter().enumerate() {
                        body=body.child(slider(title,i,r.adjust[i],(if i==4 {0} else {-100},100),c,cx));
                    }
                } else {
                    let mut list=row().w_full().flex_wrap().gap(px(6.));
                    for (i,(name,_)) in FILTERS.into_iter().enumerate() {
                        list=list.child(choice(50+i,name,i==r.filter,Action::Filter(i),c,cx));
                    }
                    body=body.child(list);
                }
            }
            Page::Masks=>{
                let mask=self.template;
                body=body.child(row().gap(px(6.)).child(choice(80,"모자이크",!mask.blur,Action::Blur(false),c,cx))
                    .child(choice(81,"흐림",mask.blur,Action::Blur(true),c,cx)))
                    .child(row().gap(px(6.)).child(choice(82,"사각형",!mask.ellipse,Action::Ellipse(false),c,cx))
                        .child(choice(83,"타원",mask.ellipse,Action::Ellipse(true),c,cx)))
                    .child(slider("강도",7,mask.strength as i16,(1,100),c,cx))
                    .child(label("그림 위를 드래그해 가릴 영역을 추가하세요.",12.,520.,c.muted))
                    .child(row().gap(px(6.)).child(choice(84,"영역 추가",false,Action::Add,c,cx))
                        .child(choice(85,"선택 삭제",false,Action::Remove,c,cx)))
                    .child(heading(crate::interface::translated!("영역 {} / 100",r.masks.len()),c));
                let mut entries=row().gap(px(5.)).flex_wrap().w_full();
                for (i,mask) in r.masks.iter().enumerate() {
                    let title=format!("{} · {}",i+1,if mask.blur {"흐림"} else {"모자이크"});
                    entries=entries.child(choice(500+i,title,Some(i)==self.selected,Action::Select(i),c,cx));
                }
                body=body.child(entries);
            }
            Page::Border=>{
                let mut list=row().w_full().gap(px(6.)).flex_wrap();
                for (i,name) in BORDERS.into_iter().enumerate() {
                    list=list.child(choice(100+i,name,r.border==i,Action::Border(i),c,cx));
                }
                body=body.child(heading("테두리",c)).child(list);
                if r.border==2 {body=body.child(slider("모서리 둥글기",6,r.radius as i16,(0,2048),c,cx));}
                else if r.border!=0 {body=body.child(slider("두께",5,r.width as i16,(0,512),c,cx));}
                if matches!(r.border,1|3|4) {
                    let mut colors=row().gap(px(6.)).flex_wrap().w_full();
                    for (i,color) in [0xffffff,0xf2e8d9,0xbf8469,0xad2932,0x179c84,0x2586da,0x514882,0x1b1b1b].into_iter().enumerate() {
                        let dot=div().rounded_full().size(px(21.)).bg(rgb(color)).border_1().border_color(rgb(if r.color==color {c.accent} else {c.edge}));
                        colors=colors.child(click(dot,("image-swatch",i),cx,move |s,w,cx|s.image_action(Action::Color(color),w,cx)));
                    }
                    body=body.child(heading("색상",c)).child(colors)
                        .child(row().gap(px(8.)).child(div().size(px(29.)).rounded(px(5.)).border_1().border_color(rgb(c.line)).bg(rgb(r.color)))
                            .child(outline(c).flex_1().h(px(33.)).child(self.fields[2].clone())));
                }
            }
        }
        body
    }
}

fn selection(mut stage:Div,r:Area,wh:(f32,f32),ellipse:bool,focus:bool,c:Colors)->Div {
    let (x,y,w,h)=(r.x*wh.0,r.y*wh.1,r.w*wh.0,r.h*wh.1);
    let color=rgb(if focus {c.accent} else {0xffffff});
    if ellipse {
        stage=stage.child(canvas(|_,_,_|(),move |bounds,_,window,_|{
            let mut path=PathBuilder::stroke(px(2.));
            for i in 0..96 {
                let (dy,dx)=(std::f32::consts::TAU*i as f32/96.).sin_cos();
                let p=bounds.center()+point(px(dx*w*0.5),px(dy*h*0.5));
                if i==0 {path.move_to(p);} else {path.line_to(p);}
            }
            path.close();
            if let Ok(path)=path.build() {window.paint_path(path,color);}
        }).absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)));
    } else {
        stage=stage.child(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).border_2().border_color(color));
    }
    if focus {
        for i in [x,x+w] {
            for j in [y,y+h] {
                stage=stage.child(div().absolute().left(px(i-5.)).top(px(j-5.)).size(px(10.)).bg(rgb(0xffffff))
                    .rounded(px(2.)).border_1().border_color(rgb(c.accent)));
            }
        }
    }
    stage
}

impl Desk {
    fn picture_stage(&self,v:&Editor,max:(f32,f32),cx:&Context<Self>)->Div {
        let c=self.c;
        let (x,y)=v.dimensions();
        let scale=(max.0/x as f32).min(max.1/y as f32);
        let (w,h)=((x as f32*scale).round().max(1.),(y as f32*scale).round().max(1.));
        let mut stage=div().relative().flex_none().w(px(w)).h(px(h)).bg(rgb(c.card)).shadow(shadow(0x050a182b,5.,16.));
        if let Some(pic)=&v.image {
            stage=stage.child(img(pic.clone()).absolute().size_full().object_fit(ObjectFit::Contain));
        }
        if v.canvas() && !v.original {
            if v.page==Page::Crop {
                let r=v.recipe.crop;
                for (x0,y0,width,height) in [(0.,0.,1.,r.y),(0.,r.y+r.h,1.,1.-r.y-r.h),
                    (0.,r.y,r.x,r.h),(r.x+r.w,r.y,1.-r.x-r.w,r.h)] {
                    if width<=0. || height<=0. {continue;}
                    stage=stage.child(div().absolute().left(px(x0*w)).top(px(y0*h)).w(px(width*w)).h(px(height*h)).bg(rgba(0x0814248f)));
                }
                stage=selection(stage,r,(w,h),false,true,c);
            } else {
                for (i,mask) in v.recipe.masks.iter().enumerate() {
                    stage=selection(stage,mask.area,(w,h),mask.ellipse,v.selected==Some(i),c);
                }
            }
            let anchor=Anchor::default();
            let cell=anchor.clone();
            stage=stage.child(canvas(move |bounds,_,_|cell.set(Some(bounds)),|_,_,_,_|{}).absolute().size_full())
                .cursor_crosshair().on_mouse_down(MouseButton::Left,cx.listener(move |s,e:&MouseDownEvent,w,cx|{
                    s.image_press(&anchor,e.position,None,w,cx);
                }));
        }
        let mut content=center().relative().flex_1().min_h_0().w_full().bg(rgb(c.soft)).overflow_hidden().child(stage);
        if v.waiting() {
            content=content.child(label(if v.editing {"원본 크기로 처리하고 있습니다…"} else {"미리보기 갱신 중…"},12.,610.,c.accent)
                .absolute().bottom(px(12.)).px(px(12.)).py(px(7.)).bg(rgb(c.tint)).rounded(px(6.)));
        }
        content
    }

    pub(crate) fn image_dialog(&self,cx:&Context<Self>)->Div {
        let Some(v)=self.work.imaging.as_ref() else {return div();};
        let c=self.c;
        let (w,h)=((self.width-42.).min(1122.),(self.height-42.).min(803.));
        let controls=if w>851. {300.} else {246.};
        let mut tabs=row().px(px(16.)).h(px(49.)).gap(px(6.)).w_full().flex_none().border_b_1().border_color(rgb(c.line));
        for (i,(page,name)) in PAGES.into_iter().enumerate() {
            tabs=tabs.child(choice(i,name,v.page==page,Action::Show(page),c,cx));
        }
        tabs=tabs.child(grow()).child(choice(6,if v.original {"편집 결과"} else {"원본 보기"},v.original,Action::Compare,c,cx));
        let header=row().h(px(51.)).w_full().px(px(16.)).flex_none().gap(px(8.)).border_b_1().border_color(rgb(c.line))
            .child(icon("Image",17.,c.accent)).child(label("이미지 편집",15.,680.,c.ink)).child(grow())
            .child(choice(7,"실행 취소",false,Action::Undo(false),c,cx).opacity(if v.history.is_empty(){0.5}else{1.}))
            .child(choice(8,"다시 실행",false,Action::Undo(true),c,cx).opacity(if v.future.is_empty(){0.5}else{1.}))
            .child(choice(9,"초기화",false,Action::Reset,c,cx))
            .child(button(square("X",c),"edit-exit",c,cx,Self::close_image));
        let options=col().w(px(controls)).h_full().flex_none().border_r_1().border_color(rgb(c.line))
            .child(div().id(("edit-options",v.page as usize)).size_full().overflow_y_scroll().child(v.options(c,cx)));
        let (a,b)=v.recipe.size;
        let hint=if v.original {"원본 보기"} else if v.canvas() {"편집 영역"} else {"결과 미리보기"};
        let image=col().h_full().flex_1().min_w_0()
            .child(self.picture_stage(v,(w-controls-44.,(h-246.).max(64.)),cx))
            .child(row().px(px(15.)).h(px(38.)).flex_none().w_full().border_t_1().border_color(rgb(c.line))
                .child(label(hint,12.,560.,c.muted)).child(grow()).child(label(crate::interface::translated!("결과 크기   {} × {} px", a, b),12.,610.,c.ink)));
        let message=if v.invalid {"1~8,192 사이 값과 #RRGGBB 색상을 확인하세요."}
            else if !v.message.is_empty() {&v.message}
            else if v.output.png_only {"선택한 그림에만 새 PNG를 연결합니다.   최대 8,192px · 20 MiB"}
            else {"새 표지 후보로 적용합니다.   최대 8,192px · 3,355만 화소 · 16 MiB"};
        let footer=row().w_full().h(px(58.)).px(px(16.)).flex_none().gap(px(9.)).border_t_1().border_color(rgb(c.line))
            .child(line(message.to_owned(),12.,550.,if v.message.is_empty() && !v.invalid {c.muted} else {c.gold}).flex_1())
            .child(button(outline(c).child(label("취소",13.,610.,c.muted)),"edit-cancel",c,cx,Self::close_image))
            .child(button(chip("Check","적용",c),"edit-apply",c,cx,Self::apply_image).opacity(if v.invalid || v.editing {0.5} else {1.}));
        let panel=card(c).w(px(w)).h(px(h)).overflow_hidden().shadow(shadow(0x06112838,12.,40.)).child(header).child(tabs)
            .child(row().min_h_0().flex_1().w_full().items_stretch().child(options).child(image)).child(footer);
        center().absolute().size_full().top_0().left_0().bg(rgba(0x0a162262)).occlude().child(panel)
            .on_mouse_move(cx.listener(Self::image_move))
            .on_mouse_up(MouseButton::Left,cx.listener(Self::image_release))
            .on_mouse_up_out(MouseButton::Left,cx.listener(Self::image_release))
    }
}
