use super::*;

fn reading() -> Result<Fixture> {
    let fixture=sandbox(None)?;
    fs::create_dir(fixture.book.parent().unwrap())?;
    fs::write(&fixture.book,b"test file")?;
    Ok(fixture)
}

fn turn(page:u32,end:i64)->Value {
    json!({"pageIndex":page,"pageCount":12,"completed":page==11,"updatedAt":end})
}

fn reader(f:&Fixture)->Result<Progress> {
    Ok(Progress::begin(&f.link,&f.book)?.unwrap().0)
}

#[test]
fn pending_turns_reopen_only_on_the_original_book_and_keep_their_dates() -> Result<()> {
    let f=reading()?;
    let mut first=reader(&f)?;
    let db=f.link.connect(true)?;
    let midnight=Local.with_ymd_and_hms(2024,6,14,0,0,0).earliest().unwrap().timestamp_millis();
    db.execute_batch("BEGIN IMMEDIATE")?;
    first.queue_turn("epub",&turn(11,midnight-1000),4.)?;
    assert!(first.waiting());
    first.queue_turn("epub",&turn(3,midnight+2000),4.)?;
    first.queue_turn("epub",&turn(4,midnight+5000),4.)?;
    let raw=first.checkpoint().unwrap().to_owned();
    assert_eq!(first.retry("epub")?,None);
    assert_eq!(f.link.history()?.count(),0);
    drop(first);
    let mut next=reader(&f)?;
    assert!(next.recover("pdf",&raw).is_none());
    assert!(reader(&reading()?)?.recover("epub",&raw).is_none());
    assert_eq!(next.recover("epub",&raw),Some(turn(4,midnight+5000)));
    db.execute_batch("ROLLBACK")?;
    assert_eq!(next.retry("epub")?,Some(raw.clone()));
    assert!(!next.waiting());
    assert!(next.retry("epub")?.is_none());
    assert!(reader(&f)?.recover("epub",&raw).is_none());
    let state=Progress::begin(&f.link,&f.book)?.unwrap().1;
    assert_eq!(state["pageIndex"],4);
    let days=db.prepare("SELECT date,seconds FROM reading_daily_activity ORDER BY date")?
        .query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,f64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(days,vec![("2024-06-13".into(),5.),("2024-06-14".into(),5.)]);
    let done=db.query_row("SELECT count(*),date FROM reading_completions",[],
        |row|Ok((row.get::<_,usize>(0)?,row.get::<_,String>(1)?)))?;
    assert_eq!(done,(1,"2024-06-13".into()));
    assert_eq!(db.query_row("SELECT count(*) FROM reading_activity_events",[],|r|r.get::<_,usize>(0))?,3);
    Ok(())
}

#[test]
fn a_new_revision_reset_or_replaced_book_cancels_the_delayed_write() -> Result<()> {
    for event in ["revision","reset","file"] {
        let f=reading()?;
        let mut first=reader(&f)?;
        let db=f.link.connect(true)?;
        let now=Local::now().timestamp_millis();
        first.save("epub",&turn(1,now),0.)?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        first.queue_turn("epub",&turn(11,now),10.)?;
        let raw=first.checkpoint().unwrap().to_owned();
        db.execute_batch("ROLLBACK")?;
        match event {
            "revision"=>reader(&f)?.save("epub",&turn(8,now),0.)?,
            "reset"=>db.execute_batch("UPDATE local_reading_activity_identity SET current_epoch_id='next'")?,
            _=>fs::write(&f.book,b"another book")?,
        }
        let error=first.retry("epub").unwrap_err();
        assert!(error.is::<ProgressChanged>());
        let (mut reopened,state)=Progress::begin(&f.link,&f.book)?.unwrap();
        assert!(reopened.recover("epub",&raw).is_none());
        assert_eq!(state["pageIndex"],if event=="revision" {8} else {1});
        for table in ["reading_activity_events","reading_daily_activity","reading_completions"] {
            assert_eq!(db.query_row(&format!("SELECT count(*) FROM {table}"),[],|r|r.get::<_,usize>(0))?,0);
        }
    }
    Ok(())
}

#[test]
fn a_permanent_write_error_is_not_a_lock_and_rolls_back_the_entire_batch() -> Result<()> {
    let f=reading()?;
    let mut first=reader(&f)?;
    let db=f.link.connect(true)?;
    let now=Local::now().timestamp_millis();
    db.execute_batch("CREATE TRIGGER stop BEFORE UPDATE ON reading_states
        WHEN NEW.page_index=3 BEGIN SELECT RAISE(ABORT,'no update'); END;
        BEGIN IMMEDIATE")?;
    first.queue_turn("epub",&turn(11,now),2.)?;
    first.queue_turn("epub",&turn(3,now+2000),2.)?;
    db.execute_batch("ROLLBACK")?;
    assert!(first.retry("epub").is_err());
    for table in ["reading_states","reading_activity_events","reading_daily_activity","reading_completions"] {
        assert_eq!(db.query_row(&format!("SELECT count(*) FROM {table}"),[],|r|r.get::<_,usize>(0))?,0);
    }
    let mut other=reader(&f)?;
    other.queue_turn("epub",&turn(1,now),0.)?;
    assert!(other.queue_turn("epub",&turn(3,now),0.).is_err());
    assert!(!other.waiting());
    Ok(())
}
