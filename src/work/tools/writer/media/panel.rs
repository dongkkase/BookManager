use super::*;

impl Desk {
    pub(in crate::work::tools::writer) fn media_dialog(&self,cx:&Context<Self>)->Div {
        let t=self.studio();
        let Some(s)=&t.session else {return div();};
        let m=&t.media;
        let c=self.c;
        let mut pane=col().w_full().p(px(13.)).gap(px(10.));
        let mut footer=row().w_full().gap(px(6.)).mt(px(5.));
        let video=matches!(m.mode,Mode::Video(_));
        let mut apply="삽입";
        if video {
            if matches!(m.mode,Mode::Video(true)) {apply="수정";}
            let url=crate::writer::video(&m.url.read(cx).content);
            pane=pane.child(label("동영상 주소",13.,600.,c.ink)).child(outline(c).w_full().child(m.url.clone()))
                .child(muted("YouTube와 Vimeo 링크를 지원합니다. 외부 재생은 기본 브라우저에서 열립니다.",c));
            if let Some(url)=url {
                pane=pane.child(row().w_full().gap(px(5.)).child(line(url.clone(),12.,560.,c.good).flex_1().min_w_0())
                    .child(button(toggle(false,"원본 열기",c),"media-open",c,cx,move|s,_,cx|if !s.automated {cx.open_url(&url);})));
            }
        } else {
            let attach=matches!(m.mode,Mode::Attach(_));
            if let Mode::Attach(a)=&m.mode {
                apply=if a.current.is_some() {"수정"} else {"연결"};
                pane=pane.child(label("연결할 텍스트",13.,600.,c.ink))
                    .child(card(c).p(px(9.)).w_full().child(muted(a.excerpt.chars().take(160).collect::<String>(),c)));
                if a.current.is_some() {
                    footer=footer.child(button(toggle(false,"연결 해제",c),"writer-unlink-audio",c,cx,|d,w,cx|d.save_media(true,w,cx)));
                }
            } else if matches!(m.mode,Mode::Audio(true)) {apply="수정";}
            pane=pane.child(row().w_full().child(label("오디오 자료",13.,610.,c.ink)).child(grow())
                .child(button(toggle(false,"파일 가져오기",c),"writer-new-audio",c,cx,Self::import_track)));
            let mut list=col().id("audio-items").w_full().max_h(px(140.)).gap(px(3.)).overflow_y_scroll();
            let mut count=0;
            for (i,a) in s.project().assets.iter().enumerate().filter(|(_,a)|a.kind=="audio") {
                let id=a.id.clone();
                let active=m.source.is_none() && m.asset==a.id;
                let line=row().w_full().flex_none().h(px(28.)).gap(px(7.)).px(px(7.)).rounded(px(6.)).when(active,|d|d.bg(rgb(c.tint)))
                    .child(icon("Music",14.,c.muted)).child(line(a.name.clone(),12.,580.,if active {c.good} else {c.ink}).flex_1().min_w_0())
                    .child(muted(bytes(a.size as u64),c));
                list=list.child(button(line,("writer-pick-audio",i),c,cx,move|d,w,cx|d.pick_track(None,&id,w,cx)));
                count+=1;
            }
            if attach {
                for (i,r) in s.flow.rows.iter().enumerate().filter(|(_,r)|r.node.kind=="audio").take(1000) {
                    let title=r.node.attr("title");
                    let tile=row().h(px(28.)).w_full().flex_none().px(px(7.)).rounded(px(6.))
                        .when(m.source==Some(i),|d|d.bg(rgb(c.tint)))
                        .child(line(crate::interface::translated!("본문에서 이동  ·  {}번째  {}",i+1,title),12.,610.,c.ink).w_full());
                    list=list.child(button(tile,("writer-move-audio",i),c,cx,move|d,w,cx|d.pick_track(Some(i),"",w,cx)));
                }
            }
            if count==0 {list=list.child(muted("MP3 또는 AAC M4A 파일을 가져오세요.",c));}
            if m.source.is_some() {list=list.child(muted("연결하면 원래 오디오 블록은 사라집니다. 실행 취소로 복원할 수 있습니다.",c));}
            pane=pane.child(list)
                .child(row().w_full().gap(px(6.))
                    .child(button(toggle(!m.background,"효과음",c),"audio-effect",c,cx,|d,_,_|d.studio_mut().media.background=false))
                    .child(button(toggle(m.background,"배경음",c),"audio-bg",c,cx,|d,_,_|d.studio_mut().media.background=true))
                    .child(button(toggle(m.repeat,"반복",c),"audio-loop",c,cx,|d,_,_|d.studio_mut().media.repeat = !d.studio().media.repeat))
                    .child(button(toggle(m.controls,"플레이어 표시",c),"audio-controls",c,cx,|d,_,_|d.studio_mut().media.controls = !d.studio().media.controls)))
                .child(row().w_full().gap(px(8.)).child(label("음량",12.,600.,c.ink))
                    .child(outline(c).w(px(71.)).child(m.volume.clone())).child(muted("%",c)).child(grow())
                    .child(button(toggle(m.playing,if m.playing {"정지"} else {"미리 듣기"},c),"audio-test",c,cx,|d,_,cx|d.preview_track(cx))));
        }
        pane=pane.child(label("제목",13.,600.,c.ink)).child(outline(c).w_full().child(m.title.clone()));
        if !m.warning.is_empty() {pane=pane.child(label(m.warning.clone(),12.,590.,0xb3493c));}
        footer=footer.child(grow()).child(button(toggle(false,"취소",c),"writer-media-cancel",c,cx,Self::close_writer_prompt))
            .child(button(toggle(true,apply,c),"writer-media-accept",c,cx,|d,w,cx|d.save_media(false,w,cx)));
        pane.child(footer)
    }
}
