use super::*;

impl Desk {
    pub(in crate::work::sharing::connection) fn delivery_probe(&self)->Value {
        let d=&self.work.share.direct;
        let Some(dialog)=&d.shipment else{return Value::Null;};
        let dest=&dialog.destination;
        let last = dialog.selected.len().checked_sub(1).and_then(|i| dialog.rows.bounds(i));
        let job=d.jobs.iter().find(|j|Some(&j.id)==dialog.job.as_ref());
        json!({"summary":dialog.summary,"device":dialog.device.as_ref().filter(|_| !d.status_failed).map(|v|&v.id),
            "failed":dest.failed,"waiting":dest.request.is_some(),"ready":dialog.block(d).is_none(),
            "depth":dest.trail.len(),"entries":dest.entries.len(),"more":dest.more.is_some(),
            "error":dialog.error.is_some(),"large":dialog.large,
            "bodyOverflow": f32::from(dialog.body.max_offset().y),"bodyOffset": f32::from(-dialog.body.offset().y),
            "filesVisible":dialog.show_files,"sources":dialog.sources,"row":dialog.review_row,"choice":dialog.peer_cursor(),
            "destinationRow":dialog.dest_row,
            "selectedChars":self.passages.count(),
            "lastFileBottom": last.map(|r| f32::from(r.bottom() - dialog.rows.scroll.bounds().bottom())),
            "fileOverflow": f32::from(dialog.rows.scroll.max_offset().y),
            "destinationOverflow": f32::from(dest.rows.scroll.max_offset().y),
            "fileOffset": f32::from(-dialog.visible_scroll(61).offset().y),
            "destinationOffset": f32::from(-dialog.visible_scroll(62).offset().y),
            "job":dialog.job,"state":job.map(|j|&j.state),"saved":job.map(|j|j.saved),"failedFiles":job.map(|j|j.failed)})
    }

    pub(in crate::work::sharing::connection) fn exercise_delivery(&mut self,op:&str,w:&mut Window,cx:&mut Context<Self>){
        assert!(self.automated && runcheck::shared_fixture(&std::env::args().collect::<Vec<_>>()).unwrap_or(false));
        let d=&mut self.work.share.direct;
        match op {
            "launch"|"large"=>{
                let data=crate::profile::source().unwrap();
                let dir=data.parent().unwrap().join("books").join(if op=="large"{"Batch"}else{"Outgoing"});
                assert_eq!(dir.canonicalize().unwrap(),dir);
                self.deliver_paths(vec![dir],w,cx);
            }
            "old"|"new"=>self.pick_device(&format!("device-{op}")),
            "first"=>self.browse_device("open",Some(0)),
            "up"|"refresh"|"more"=>self.browse_device(op,None),
            "clear"|"all"=>d.shipment.as_mut().unwrap().change(None,op=="all"),
            "exclude-root" | "restore-root" => d.shipment.as_mut().unwrap().change(Some(0), op == "restore-root"),
            "omit"=>d.shipment.as_mut().unwrap().change(Some(1),false),
            "confirm"=>d.shipment.as_mut().unwrap().large=true,
            "send"=>self.enqueue_delivery(w,cx),
            "rescan"=>self.inspect_delivery(w,cx),
            "close"=>self.dismiss_delivery(w, cx),
            "cancel"=>{
                let job=d.jobs.iter().find(|j|d.shipment.as_ref().is_some_and(|t|t.job.as_ref()==Some(&j.id))).unwrap().clone();
                self.cancel_delivery(job, w, cx);
            }
            _=>panic!("unknown delivery command"),
        }
    }
}
