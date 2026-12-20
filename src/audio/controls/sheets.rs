use super::*;

impl Panel {
    pub(super) fn playlist(&self,dialog:bool,cx:&Context<Self>)->AnyElement {
        let c=self.c;
        let list=&self.now.playlist;
        if !list.ready || list.failed || list.queue.len()<=1 {
            let text=if !list.ready {"오디오북을 불러오는 중입니다."}
                else if list.failed {"재생목록을 불러오지 못했습니다."}else{"같은 폴더에 다른 오디오 파일이 없습니다."};
            return center().flex_1().child(label(text,13.,520.,c.muted)).into_any_element();
        }
        uniform_list(if dialog {"playlist-dialog"}else{"playlist-main"},list.queue.len(),cx.processor(
            |s,range:std::ops::Range<usize>,_,cx|{
                let c=s.c;
                let list=&s.now.playlist;
                range.filter_map(|i|{
                    let path=list.queue.get(i)?;
                    let here=i==list.index;
                    let fg=if here {c.accent}else{c.muted};
                    let node=row().w_full().h(px(44.)).gap(px(12.)).px(px(14.)).rounded(px(8.))
                        .when(here,|n|n.bg(rgb(c.tint)))
                        .child(center().w(px(26.)).flex_none().when(here,|n|n.child(icon("AudioLines",15.,fg)))
                            .when(!here,|n|n.child(label((i+1).to_string(),12.,580.,fg))))
                        .child(line(track::name(path),13.,if here {680.}else{530.},if here {fg}else{c.ink}).flex_1())
                        .when(here,|n|n.child(label(clock(s.now.status.duration),12.,610.,fg)));
                    Some(tap(cx,("track",i),Action::Open(i),node))
                }).collect::<Vec<_>>()
            }
        )).track_scroll(if dialog {&self.list}else{&self.queue}).w_full().flex_1().min_h_0().into_any_element()
    }

    fn marks(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let marks=&self.now.status.marks;
        let new=center().w_full().h(px(38.)).flex_none().gap(px(7.)).rounded(px(7.)).bg(rgb(c.accent))
            .child(icon("Plus",15.,c.button)).child(label("현재 위치에 북마크 추가",13.,670.,c.button));
        let panel=col().w_full().flex_1().gap(px(10.)).child(tap(cx,"add-mark",Action::Send(Command::Mark),new)
            .hover(move|n|n.bg(rgb(mix(c.accent,c.ink,0.12)))));
        if marks.is_empty() {
            return panel.child(center().flex_1().child(label("저장된 북마크가 없습니다.",13.,530.,c.muted)));
        }
        panel.child(uniform_list("audio-bookmarks",marks.len(),cx.processor(
            |s,range:std::ops::Range<usize>,_,cx|{
                let c=s.c;
                range.filter_map(|i|{
                    let time=*s.now.status.marks.get(i)?;
                    let select=row().flex_1().h(px(38.)).px(px(9.)).gap(px(8.)).rounded(px(7.))
                        .child(icon("Bookmark",14.,c.accent)).child(label(crate::interface::translated!("북마크 {}",i+1),13.,620.,c.ink))
                        .child(grow()).child(label(clock(time),12.,620.,c.accent));
                    Some(row().h(px(44.)).w_full().gap(px(8.)).border_b_1().border_color(rgb(c.line))
                        .child(tap(cx,("goto-mark",i),Action::Send(Command::Seek(time)),select))
                        .child(tip(tap(cx,("remove-mark",i),Action::Send(Command::Delete(time)),square("Trash2",c)),"삭제",c)))
                }).collect::<Vec<_>>()
            }
        )).track_scroll(&self.bookmarks).flex_1().min_h_0().w_full())
    }

    fn info(&self)->Div {
        let c=self.c;
        let fields=&self.now.details.fields;
        let mut rows=col().w_full().flex_none().pb(px(10.));
        for (key,name,unit) in [
            ("title","제목",""),("writer","아티스트",""),("album","앨범",""),("album_artist","앨범 아티스트",""),
            ("composer","작곡가",""),("genre","장르",""),("publish_date","연도",""),("track_number","트랙",""),
            ("disc_number","디스크",""),("duration_seconds","재생 시간",""),("bitrate","비트율"," kbps"),
            ("sample_rate","샘플링 주파수"," Hz"),("channels","채널",""),("codec","코덱",""),
            ("container","컨테이너",""),("size","파일 크기",""),("file","파일명",""),
        ] {
            let text=match key {
                "file"=>track::name(self.now.playlist.path()),
                "duration_seconds"=>clock(self.now.status.duration),
                "title"=>self.now.details.title.clone(),
                "track_number"|"disc_number"=>{
                    let index=fields.get(key).cloned().unwrap_or_default();
                    let total=if key=="track_number" {"track_total"}else{"disc_total"};
                    fields.get(total).map_or_else(||index.clone(),|n|format!("{index} / {n}"))
                }
                _=>fields.get(key).map_or_else(String::new,|v|format!("{v}{unit}")),
            };
            if text.is_empty() {continue;}
            rows=rows.child(row().w_full().min_h(px(37.)).flex_none().py(px(7.)).border_b_1().border_color(rgb(c.line))
                .child(label(name,12.,580.,c.muted).w(px(126.)).flex_none())
                .child(label(text,13.,590.,c.ink).whitespace_normal().flex_1().min_w_0()));
        }
        rows
    }

    fn options(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let s=&self.now.status;
        let p=s.prefs;
        let button=|name:&'static str,i:usize,text:String,selected:bool,action:Action|{
            let node=center().flex_1().h(px(32.)).rounded(px(7.)).border_1()
                .bg(rgb(if selected {c.tint}else{c.card})).border_color(rgb(if selected {c.accent}else{c.line}))
                .child(label(text,12.,if selected {660.}else{530.},if selected {c.accent}else{c.ink}));
            tap(cx,(name,i),action,node)
        };
        let mut body=col().w_full().flex_none().gap(px(16.)).pb(px(8.));
        if self.sheet==Sheet::Settings {
            for (forward,label_text,field,n) in [
                (false,"되감기 간격","skip-back",p.back),(true,"앞으로 감기 간격","skip-front",p.forward)
            ] {
                let mut choices=row().w_full().gap(px(5.)).child(label(label_text,13.,590.,c.ink).flex_none().w(px(120.)));
                for seconds in SKIPS {
                    choices=choices.child(button(field,seconds as usize,format!("{seconds}s"),n==seconds,
                        Action::Send(Command::Interval(forward,seconds))));
                }
                body=body.child(choices);
            }
            let check=row().w_full().h(px(31.)).rounded(px(6.)).gap(px(9.))
                .child(icon(if p.continuous {"SquareCheck"}else{"Square"},16.,if p.continuous {c.accent}else{c.muted}))
                .child(label("트랙 종료 후 다음 트랙 자동 재생",13.,570.,c.ink));
            body=body.child(tap(cx,"continuous",Action::Send(Command::Continuous),check)).child(hairline(c.line))
                .child(label("재생 속도",13.,640.,c.ink));
        }
        let mut rates=row().w_full().gap(px(5.));
        for (i,speed) in SPEEDS.iter().enumerate() {
            rates=rates.child(button("select-rate",i,format!("{speed}×"),p.speed==i,Action::Send(Command::Rate(i))));
        }
        body=body.child(rates);
        if self.sheet==Sheet::Rates {return body;}
        body=body.child(row().gap(px(8.)).w_full().child(label(crate::interface::translated!("음량 · {}%",format_args!("{:.0}",self.value(true)*100.)),13.,590.,c.ink)
            .w(px(114.)).flex_none()).child(self.slider("settings-volume",true,cx)))
            .child(hairline(c.line)).child(label("취침 타이머",13.,640.,c.ink));
        for part in 0..3 {
            let mut line=row().gap(px(6.)).w_full();
            for i in (part*3)..(part*3+3) {
                let (name,picked,action)=match i {
                    0=>("사용 안 함".into(),s.sleep==Sleep::Off,Action::Send(Command::Sleep(Sleep::Off))),
                    1=>("현재 트랙 끝".into(),s.sleep==Sleep::End,Action::Send(Command::Sleep(Sleep::End))),
                    _=>{
                        let t=state::MINUTES[i-2];
                        (crate::interface::translated!("{}분", t),matches!(s.sleep,Sleep::Timer(n,_) if t==n),Action::Timer(t))
                    }
                };
                line=line.child(button("timer",i,name,picked,action));
            }
            body=body.child(line);
        }
        body
    }

    pub(super) fn dialog(&self,height:f32,cx:&Context<Self>)->Div {
        let c=self.c;
        let (title,target)=match self.sheet {
            Sheet::Info=>("파일 정보",670.),
            Sheet::List=>("재생목록",570.),
            Sheet::Bookmarks=>("북마크",(155.+44.*self.now.status.marks.len() as f32).clamp(214.,540.)),
            Sheet::Rates=>("재생 속도",122.),
            _=>("재생 설정",562.),
        };
        let close=Action::Sheet(Sheet::None);
        let mut sheet=col().rounded(px(14.)).overflow_hidden().w(px(510.)).h(px(target.min(height*0.90)))
            .bg(rgb(c.card)).border_1().border_color(rgb(c.line)).shadow(shadow(0x0b1b3a35,12.,36.))
            .child(row().w_full().h(px(56.)).flex_none().border_b_1().border_color(rgb(c.line)).justify_between().px(px(18.))
                .child(label(title,16.,690.,c.ink)).child(tip(tap(cx,"close-sheet",close,square("X",c)),"닫기  Esc",c)));
        let inside=col().flex_1().p(px(16.));
        sheet=sheet.child(match self.sheet {
            Sheet::List=>inside.child(self.playlist(true,cx)).into_any_element(),
            Sheet::Bookmarks=>inside.child(self.marks(cx)).into_any_element(),
            _=>inside.id("audio-scroll").overflow_y_scroll().track_scroll(&self.settings)
                .child(if self.sheet==Sheet::Info {self.info()}else{self.options(cx)}).into_any_element(),
        });
        center().absolute().inset_0().bg(rgba(0x09183055)).occlude()
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
                cx.stop_propagation();
                s.act(close,w,cx);
            }))
            .child(sheet.occlude().on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation()))
    }
}
