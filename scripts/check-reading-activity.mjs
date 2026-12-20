import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { basename, dirname, join } from 'node:path';
import { exchangeReadingActivity, readingActivityIdentity } from '../backup/legacy2/electron/readive/readingActivity.js';

export async function checkReadingActivity({txn,original,token,library,source}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const db=library.getConnection();
    const { current_epoch_id:epochId, source_id:own }=readingActivityIdentity(db);
    const route='reading-activity';
    const send=(records=[],extra={},bearer=original)=>txn(200,route,{records,...extra},bearer);
    const row=id=>db.prepare('SELECT * FROM synced_reading_activity_days WHERE device_id=?').get(id);
    const book='reading_book_'+'a'.repeat(64);
    const updatedAt='2025-02-10T12:00:00.000Z';
    const deviceId='mobile-fixture-42';
    const day={bookKeys:[book],deletedAt:null,deviceId,writerDeviceId:deviceId,durationSeconds:120,
        epochId,localDate:'2025-02-10',pageTurnCount:3,revision:1,updatedAt};
    const reset={id:'reading_statistics_reset',deletedAt:null,revision:12,resetAt:updatedAt,updatedAt,
        writerDeviceId:deviceId,epochId:'reading_statistics_epoch_fixture'};
    const prior=db.prepare('SELECT * FROM synced_reading_statistics_resets').all();
    const count=()=>db.prepare('SELECT count(*) AS n FROM reading_completions').get().n;
    const completions=count();
    const previous=db.prepare('SELECT * FROM reading_monthly_goals').all();
    await txn(401,route,{records:[day]});
    await txn(400,route,{records:[],cursor:'invalid'},original);
    for(const patch of [{durationSeconds:-1},{pageTurnCount:1.1},{revision:0},{writerDeviceId:'someone'},
        {localDate:'2026-02-30'},{bookKeys:[book,book]},{path:'test'},{bookKeys:['abc']},{bookKeys:Array(257).fill(book)}]){
        await txn(400,route,{records:[day,{...day,...patch}],reset},original);
    }
    assert.equal(row(deviceId),undefined);
    db.exec("CREATE TRIGGER fixture_reject_day BEFORE INSERT ON synced_reading_activity_days WHEN NEW.device_id='mobile-fixture-42' BEGIN SELECT RAISE(ABORT, 'fixture'); END;");
    try {await txn(500,route,{records:[day],reset},original);}
    finally {db.exec('DROP TRIGGER fixture_reject_day');}
    assert.equal(readingActivityIdentity(db).current_epoch_id,epochId);
    assert.deepEqual(db.prepare('SELECT * FROM synced_reading_statistics_resets').all(),prior);
    const path=join(dirname(source),'books','private-name.txt');
    db.prepare('INSERT INTO reading_daily_activity (date,path,seconds,reading_epoch_id) VALUES (?,?,?,?)')
        .run('2019-01-01',path,31.5,epochId);
    const data=await send([day]);
    const ownRow=data.records.find(v=>v.deviceId===own && v.localDate==='2019-01-01');
    const key=createHash('sha256').update('deviceBook\0'+own+'\0'+path).digest('hex');
    assert.equal(ownRow.durationSeconds,31);
    assert.deepEqual(ownRow.bookKeys,['reading_book_'+key]);
    assert.equal(row(deviceId).duration_seconds,120);
    assert.ok(!JSON.stringify(data).includes('private-name'));
    const {changed,...old}=await exchangeReadingActivity({records:[day]},library);
    assert.equal(changed,false);
    assert.deepEqual(data,old);
    assert.deepEqual(await send([day,{...ownRow,durationSeconds:9000,revision:900}],{},token),data);
    await send([{...day,durationSeconds:208,revision:2}]);
    await send([day]);
    assert.equal(row(deviceId).duration_seconds,208);
    await send([{...day,revision:2,deletedAt:updatedAt}]);
    await send([{...day,revision:2}]);
    assert.equal(row(deviceId).deleted_at,updatedAt);

    // A valid batch larger than the ordinary web server limit requires multiple pages.
    const keys=Array.from({length:128},(_,n)=>'reading_book_'+n.toString(16).padStart(64,'0'));
    const many=Array.from({length:111},(_,n)=>{
        const writerDeviceId='relay-'+String(n).padStart(3,'0');
        return {...day,writerDeviceId,deviceId:writerDeviceId,bookKeys:keys};
    });
    const received=[];
    let cursor=null;
    do {
        const page=await send(cursor?[]:many,{cursor});
        const {changed:again,...priorPage}=await exchangeReadingActivity({records:[],cursor},library);
        assert.equal(again,false);
        assert.deepEqual(page,priorPage);
        if(page.nextCursor)assert.equal(page.records.length,50);
        cursor=page.nextCursor;
        received.push(...page.records.filter(v=>v.deviceId.startsWith('relay-')));
        assert.ok(received.length<=many.length);
    } while(cursor);
    assert.deepEqual(received,many);
    const switched=await send([{...day,revision:3,epochId:reset.epochId,durationSeconds:20}],{reset});
    assert.deepEqual(switched.reset,reset);
    assert.equal(switched.epochId,reset.epochId);
    assert.equal((await send([day],{reset:{...reset,epochId,revision:1}})).epochId,reset.epochId);
    assert.equal(row(deviceId).duration_seconds,20);
    assert.equal(count(),completions);
    assert.deepEqual(db.prepare('SELECT * FROM reading_monthly_goals').all(),previous);
    assert.equal(db.prepare('SELECT seconds FROM reading_daily_activity WHERE path=?').get(path).seconds,31.5);
    console.log('독서 활동 · 같은 날의 누적 시간, 중복·삭제·이전 버전, 초기화, 오류 복구, 기존 앱과 모든 페이지 대조 통과');
}
