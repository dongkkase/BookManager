use super::*;
use crate::work::panel::check;
use crate::work::sharing::panel::hint;

fn area(c:Colors)->Div {
    col().h_full().min_w_0().rounded(px(10.)).p(px(14.)).gap(px(10.)).bg(rgb(c.panel))
        .border_1().border_color(rgb(c.line)).overflow_hidden()
}

impl Desk {
    fn transfer_status(&self,job:&Progress,index:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let name=d.devices.iter().find(|dev|dev.id==job.device).map_or("연결 해제된 기기",|v|v.name.as_str());
        let origin=if job.mobile {"모바일 요청"}else{"PC에서 전송"};
        let date=chrono::DateTime::parse_from_rfc3339(&job.created).ok()
            .map(|t|t.with_timezone(&chrono::Local).format("%m.%d %H:%M").to_string()).unwrap_or_default();
        let color=match job.state.as_str(){
            "completed"=>c.good,"cancelled"=>c.muted,"failed"=>0xd05045,
            _ if job.failed>0=>0xd05045,_=>c.accent,
        };
        let mut head=row().w_full().gap(px(7.)).child(dot(4.,color)).child(label(job.status(),12.,660.,color))
            .child(line(job.title.clone(),13.,630.,c.ink).flex_1()).child(label(date,11.,520.,c.muted));
        if d.running() && !d.busy && !job.done(){
            let item=job.clone();
            head=head.child(button(outline(c).child(label("전송 취소",12.,620.,0xd05045)),("cancel-delivery",index),c,cx,
                move|s,_,cx|s.cancel_delivery(item.clone(),cx)));
        }
        let mut detail=format!("{origin}   ·   {name}");
        if !job.destination.is_empty(){detail.push_str(&format!("   /   {}",job.destination));}
        let mut count=crate::interface::translated!("{} / {}개   ·   {}",number(job.saved),number(job.total),bytes(job.size));
        if job.failed>0 {count.push_str(&crate::interface::translated!("   ·   실패 {}개",job.failed));}
        let fraction=job.saved.min(job.total) as f32/job.total.max(1) as f32;
        col().gap(px(7.)).w_full().flex_none().child(head)
            .child(row().w_full().gap(px(12.)).child(line(detail,12.,550.,c.muted).flex_1()).child(label(count,12.,590.,color)))
            .child(div().w_full().h(px(4.)).rounded_full().bg(rgb(c.line))
                .child(div().h_full().rounded_full().bg(rgb(color)).w(relative(fraction))))
    }

    pub(in crate::work::sharing::connection) fn transfers_box(&self,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let mut head=row().gap(px(8.)).child(icon("Send",17.,c.accent)).child(label("전송 작업",16.,700.,c.ink))
            .child(label(number(d.jobs.len()),13.,650.,c.accent)).child(grow());
        if !d.busy && self.lib.shared.is_some(){
            head=head.child(button(chip("Send","리디브로 전송",c),"send-picker",c,cx,Self::choose_delivery));
        }
        let mut group=card(c).w_full().flex_none().p(px(20.)).gap(px(15.)).child(head);
        if d.jobs.is_empty(){
            group=group.child(hint("아직 전송 작업이 없습니다. 서재에서 책이나 폴더를 선택해 보낼 수 있습니다.",c));
        }else{
            let list=uniform_list("send-tasks",d.jobs.len(),cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
                range.filter_map(|i|s.work.share.direct.jobs.get(i).map(|job|
                    col().w_full().h(px(88.)).justify_center().child(s.transfer_status(job,i,cx)))).collect::<Vec<_>>()
            })).w_full().h(px(88.*d.jobs.len().min(5) as f32));
            group=group.child(list);
        }
        group
    }

    fn delivery_devices(&self,dialog:&Dialog,cx:&Context<Self>)->Div {
        let c=self.c;
        let d=&self.work.share.direct;
        let mut head=row().flex_none().gap(px(10.)).child(label("받을 기기",14.,670.,c.ink));
        if !d.running() || d.devices.is_empty(){
            return head.child(line(if !d.running() {"연동이 꺼져 있습니다."}else{"등록된 기기가 없습니다."},13.,550.,c.muted).flex_1())
                .child(button(chip("Smartphone","리디브 연동",c),"delivery-devices",c,cx,|s,w,cx|{
                    s.dismiss_delivery(cx);
                    s.open_services(w,cx);
                    s.show_direct(w,cx);
                }));
        }
        let mut group=row().flex_1().gap(px(6.)).h(px(40.)).id("send-devices").overflow_x_scroll();
        for (i,v) in d.devices.iter().enumerate(){
            let on=dialog.device.as_ref().is_some_and(|dev|dev.same(v));
            let id=v.id.clone();
            let color=if on {c.accent}else{c.ink};
            let pill=outline(c).max_w(px(225.)).h(px(34.)).bg(rgb(if on {c.tint}else{c.card}))
                .border_color(rgb(if on {color}else{c.line})).child(icon("Smartphone",15.,color))
                .child(line(v.name.clone(),13.,620.,color));
            group=group.child(button(pill,("pick-send-device",i),c,cx,move|s,_,_|s.pick_device(&id)));
        }
        head=head.child(group);
        head
    }

    fn destination_entry(&self,index:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let Some(dest)=self.work.share.direct.shipment.as_ref().map(|t|&t.destination) else{return div();};
        let Some(v)=dest.entries.get(index) else{return div();};
        let folder=v.kind=="directory";
        let node=row().w_full().gap(px(8.)).h(px(35.)).px(px(7.)).rounded(px(6.))
            .child(icon(if folder {"Folder"}else{"File"},15.,if folder {c.accent}else{c.muted}))
            .child(line(v.name.clone(),13.,560.,if folder {c.ink}else{c.muted}).flex_1());
        if !folder{return node.child(label(v.size.map_or_else(||crate::interface::tr("파일").into(),bytes),11.,500.,c.muted));}
        let node=node.child(icon("ChevronRight",14.,c.muted));
        if dest.request.is_some() || dest.failed{return node.opacity(0.6);}
        div().child(button(node,("dest-open",index),c,cx,move|s,_,_|s.browse_device("open",Some(index))))
    }

    fn destinations_box(&self,dialog:&Dialog,cx:&Context<Self>)->Div {
        let c=self.c;
        let dest=&dialog.destination;
        let mut head=row().gap(px(4.)).h(px(30.)).flex_none().child(label("저장 위치",15.,680.,c.ink)).child(grow());
        if dest.trail.len()>1{
            head=head.child(button(square("ArrowUp",c),"dest-up",c,cx,|s,_,_|s.browse_device("up",None)));
        }
        if dialog.device.is_some(){
            head=head.child(button(square("RefreshCw",c),"dest-refresh",c,cx,|s,_,_|s.browse_device("refresh",None)));
        }
        let mut group=area(c).w(relative(0.415)).flex_none().child(head);
        if dialog.device.is_none() || !self.work.share.direct.running(){
            return group.child(hint("받을 기기를 연결하면 보관함이 표시됩니다.",c));
        }
        if !dest.trail.is_empty(){
            group=group.child(row().gap(px(7.)).flex_none().child(icon("FolderOpen",15.,c.accent))
                .child(line(dest.path(),13.,640.,c.accent).flex_1()));
        }
        if dest.failed {
            group=group.child(hint("보관함을 불러오지 못했습니다. 기기 연결을 확인한 뒤 새로 고치세요.",c));
        }else if dest.request.is_some(){
            group=group.child(hint("보관함을 불러오는 중입니다.",c));
        }else if dest.entries.is_empty(){
            group=group.child(hint("빈 폴더입니다. 이 위치에 저장할 수 있습니다.",c));
        }
        if !dest.entries.is_empty(){
            let list=uniform_list("send-dest",dest.entries.len(),cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
                range.map(|i|s.destination_entry(i,cx)).collect::<Vec<_>>()
            })).size_full().track_scroll(&dest.scroll);
            group=group.child(div().flex_1().min_h_0().child(list));
        }
        if !dest.failed && dest.more.is_some() && dest.request.is_none(){
            group=group.child(button(chip("ChevronDown","더 보기",c),"dest-more",c,cx,|s,_,_|s.browse_device("more",None)));
        }
        group
    }

    fn transfer_entry(&self,index:usize,cx:&Context<Self>)->Div {
        let c=self.c;
        let Some(dialog)=&self.work.share.direct.shipment else{return div();};
        let item=row().w_full().h(px(33.)).rounded(px(6.)).px(px(6.)).gap(px(7.));
        if dialog.sources {
            return item.child(line(dialog.paths.get(index).map(|p|p.to_string_lossy().into_owned()).unwrap_or_default(),12.,550.,c.muted));
        }
        let Some(v)=dialog.plan.as_ref().and_then(|p|p.items.get(index)) else{return div();};
        let checked=dialog.selected[index];
        let locked=v.skip.is_some() || v.parent.is_some_and(|p|!dialog.selected[p]);
        let size=v.skip.map_or_else(||if v.folder {crate::interface::tr("폴더").into()}else{bytes(v.total())},str::to_string);
        let path=if v.folder {format!("{}/",v.relative)}else{v.relative.clone()};
        let item=item.child(check(checked as usize,1,c)).child(line(path,12.5,550.,if checked {c.ink}else{c.muted}).flex_1())
            .child(label(size,11.,520.,if v.skip.is_some(){0xd67c31}else{c.muted}));
        if locked{return item.opacity(0.65);}
        div().child(button(item,("send-row",index),c,cx,move|s,_,_|{
            if let Some(d)=&mut s.work.share.direct.shipment{d.change(Some(index),!checked);}
        }))
    }

    fn review_box(&self,dialog:&Dialog,cx:&Context<Self>)->Div {
        let c=self.c;
        let mut head=row().h(px(30.)).flex_none().gap(px(6.)).child(label("전송 목록",15.,680.,c.ink)).child(grow());
        if !dialog.busy(){
            head=head.child(button(chip("RefreshCw","다시 검사",c),"send-rescan",c,cx,Self::inspect_delivery));
        }
        let mut area=area(c).flex_1().child(head);
        let Some(plan)=&dialog.plan else{
            return area.child(hint(if dialog.scanning {"하위 폴더와 파일을 검사하는 중입니다."}else{"다시 검사해 주세요."},c));
        };
        let sum=dialog.summary;
        let bar=row().gap(px(6.)).justify_between().flex_none();
        let mut stats=bar;
        for (key,val) in [("파일",number(sum.files)),("폴더",number(sum.folders)),("전체 용량",bytes(sum.bytes))]{
            stats=stats.child(col().gap(px(3.)).child(label(key,11.5,570.,c.muted)).child(label(val,15.,680.,c.ink)));
        }
        area=area.child(stats);
        let extra=sum.metadata_bytes+sum.cover_bytes;
        if extra>0{area=area.child(line(crate::interface::translated!("메타데이터와 표지 {} 포함",bytes(extra)),12.,550.,c.muted));}
        let toggle=if dialog.sources {crate::interface::tr("전송 목록").to_string()}else{crate::interface::translated!("원본 {}개",number(dialog.paths.len()))};
        let mut tools=row().gap(px(6.)).flex_none().child(button(outline(c).child(label(toggle,12.,580.,c.muted)),"send-roots",c,cx,|s,_,_|{
            if let Some(d)=&mut s.work.share.direct.shipment {
                d.sources= !d.sources;
                d.list=UniformListScrollHandle::new();
            }
        })).child(grow());
        if !dialog.sources{
            for (all,text) in [(true,"전체 선택"),(false,"모두 제외")] {
                tools=tools.child(button(outline(c).child(label(text,12.,590.,c.accent)),("send-include",all as usize),c,cx,move|s,_,_|{
                    if let Some(d)=&mut s.work.share.direct.shipment{d.change(None,all);}
                }));
            }
        }
        let count=if dialog.sources {dialog.paths.len()}else{plan.items.len()};
        let list=uniform_list("send-list",count,cx.processor(|s,range:std::ops::Range<usize>,_,cx|{
            range.map(|i|s.transfer_entry(i,cx)).collect::<Vec<_>>()
        })).size_full().track_scroll(&dialog.list);
        area=area.child(tools).child(div().flex_1().min_h_0().child(list));
        let skipped=plan.items.iter().filter(|v|v.skip.is_some()).count();
        if skipped!=0{area=area.child(line(crate::interface::translated!("보낼 수 없는 항목 {}개 제외",number(skipped)),12.,590.,0xd67c31));}
        area
    }

    pub(crate) fn delivery_view(&self,cx:&Context<Self>)->Option<Div> {
        let d=&self.work.share.direct;
        let dialog=d.shipment.as_ref()?;
        let c=self.c;
        let mut outer=card(c).w(px((self.width-32.).clamp(320.,976.))).max_w_full().p(px(22.)).gap(px(15.)).overflow_hidden()
            .child(row().flex_none().gap(px(10.)).child(icon("Send",19.,c.accent)).child(label("리디브로 전송",20.,710.,c.ink))
                .child(grow()).child(button(square("X",c),"send-close",c,cx,|s,_,cx|s.dismiss_delivery(cx))));
        let mut bottom=row().flex_none().gap(px(8.));
        if let Some(id)=&dialog.job {
            if let Some(job)=d.jobs.iter().find(|j|&j.id==id) {
                outer=outer.child(self.transfer_status(job,d.jobs.len(),cx));
                if !job.done(){
                    let msg=if job.state=="accepted" {"기기에서 수신 중입니다. 이 창을 닫아도 전송은 계속됩니다."}
                        else{"리디브에서 전송 요청을 수락하세요. 이 창을 닫아도 전송은 계속됩니다."};
                    outer=outer.child(hint(msg,c));
                }
            }else{outer=outer.child(hint("전송을 요청했습니다. 리디브 연동 화면에서 진행 상황을 확인하세요.",c));}
            bottom=bottom.child(grow()).child(button(outline(c).child(label("닫기",13.,620.,c.ink)),"send-done",c,cx,|s,_,cx|s.dismiss_delivery(cx)));
        }else{
            let block=dialog.block(d.running());
            let small=self.width<680.;
            let content=if small {col().h(px(630.)).flex_none()}else{row().flex_1().min_h_0()};
            let locations=self.destinations_box(dialog,cx).when(small,|n|n.w_full().h(px(235.)));
            let content=content.w_full().gap(px(14.)).child(locations).child(self.review_box(dialog,cx));
            let mut main=col().w_full().gap(px(12.)).child(self.delivery_devices(dialog,cx)).child(content);
            if dialog.summary.large() && !dialog.summary.blocked(){
                main=main.child(button(row().flex_none().h(px(28.)).gap(px(7.)).child(check(dialog.large as usize,1,c))
                    .child(label("용량과 파일 수를 확인했습니다. 대량 전송을 진행합니다.",12.,630.,0xd67c31)),
                    "send-large",c,cx,|s,_,_|{
                        if let Some(d)=&mut s.work.share.direct.shipment && !d.sending {d.large= !d.large;}
                    }));
            }
            if let (Some(device),Some(dest))=(&dialog.device,dialog.destination.selection()){
                main=main.child(line(crate::interface::translated!("{}   ·   저장 위치   {}",device.name,dest["name"].as_str().unwrap_or("")),13.,630.,c.accent).flex_none());
            }
            main=main.child(hint("PC의 원본은 그대로 유지됩니다. 받을 기기의 남은 저장 공간을 확인하세요.",c));
            if let Some(error)=&dialog.error{main=main.child(hint(error,c).text_color(rgb(0xd05045)));}
            outer=outer.h(px((self.height-32.).clamp(340.,715.)));
            if small || self.height<665. {
                outer=outer.child(col().flex_1().min_h_0().id("send-compact").overflow_y_scroll()
                    .child(main.min_h(px(if small {820.}else{580.})).flex_none()));
            }else{
                outer=outer.child(main.flex_1().min_h_0());
            }
            let send=outline(c).gap(px(7.)).h(px(36.)).px(px(15.)).bg(rgb(c.accent))
                .child(icon("Send",15.,0xffffff)).child(label(if dialog.sending {"요청 중"}else{"전송 시작"},13.,660.,0xffffff));
            bottom=bottom.child(line(block.unwrap_or("리디브에서 전송 요청을 수락하면 시작합니다."),12.,560.,c.muted).flex_1())
                .child(button(outline(c).h(px(36.)).child(label("취소",13.,620.,c.ink)),"send-dismiss",c,cx,|s,_,cx|s.dismiss_delivery(cx)));
            bottom=if block.is_none(){bottom.child(click(send,"send-start",cx,Self::enqueue_delivery).hover(|n|n.opacity(0.87)))}
                else{bottom.child(send.opacity(0.48))};
        }
        Some(center().absolute().inset_0().occlude().bg(rgba(0x13223a70)).child(outer.child(hairline(c.line)).child(bottom)))
    }
}
