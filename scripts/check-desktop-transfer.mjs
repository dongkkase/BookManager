// Exercise the desktop dialog and the mobile HTTP contract using temporary files only.
import assert from 'node:assert/strict';
import { basename, dirname, join } from 'node:path';
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { ReadiveStore } from '../backup/legacy2/electron/readive/store.js';

export async function checkDesktopTransfer({source, folder, original, home, txn, token, control, check, press, run}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && folder===join(dirname(source),'books'));
    const dir=join(folder,'Outgoing');
    mkdirSync(dir);
    writeFileSync(join(dir,'A.txt'),'first page');
    writeFileSync(join(dir,'B.txt'),'second page');
    writeFileSync(join(dir,'unused.tmp'),'skip');
    const large=join(folder,'Batch');
    mkdirSync(large);
    for(let n=0;n<101;n++) writeFileSync(join(large,n+'.txt'),'entry '+n);

    const send=async op=>(await control('send-'+op)).delivery;
    const wait=async test=>(await check(d=>d.delivery && test(d.delivery))).delivery;
    const api=(path,body)=>txn(200,path,body,original);
    const request=async (bearer=original)=>{
        const {requests}=await txn(200,'destination-requests',undefined,bearer);
        assert.equal(requests.length,1);
        return requests[0];
    };
    const entry={id:'anthology',kind:'directory',name:'단편집',size:null};
    const page={parentId:null,name:'내 보관함',entries:[entry],nextCursor:'next',revision:'r1'};
    const root=async ()=>{
        const next=await request();
        assert.equal(next.parentId,null);
        assert.equal(next.cursor,null);
        await api('destinations/'+next.id,page);
        return wait(t=>t.ready || (!t.waiting && t.summary.files>100));
    };
    await control('top');
    const choose = await send('launch');
    assert.equal(choose.device, null);
    assert.ok(!choose.waiting && !choose.ready);
    assert.equal((await press('tab')).modal, 'send-devices');
    assert.equal((await press('space')).direct.delivery.choice, 0);
    assert.equal((await press('down')).direct.delivery.choice, 1);
    assert.equal((await press('escape')).direct.delivery.choice, null);
    for (const [key, choice] of [['up', 0], ['up', 0], ['pagedown', 2], ['down', 2], ['pageup', 0],
        ['f4', null], ['f4', 0], ['alt-up', null], ['down', 0], ['end', 2]]) {
        const { delivery } = (await press(key)).direct;
        assert.equal(delivery.choice, choice);
        assert.equal(delivery.device, null);
        assert.ok(!delivery.waiting);
    }
    const rescan = await press('tab');
    assert.equal(rescan.modal, 'send-rescan');
    assert.equal(rescan.direct.delivery.choice, null);
    assert.equal(rescan.direct.delivery.device, null);
    assert.equal((await press('tab')).modal, 'send-files');
    assert.ok(!(await press('space')).direct.delivery.filesVisible);
    assert.ok((await press('enter')).direct.delivery.filesVisible);
    assert.equal((await press('tab')).modal, 'send-include');
    assert.equal((await press('tab')).modal, 'send-include');
    const firstRow = (await press('tab')).direct.delivery;
    assert.equal(firstRow.row, 0);
    assert.equal(Math.abs(firstRow.bodyOffset), 0);
    const down = (await press('down')).direct.delivery;
    assert.equal(down.row, 0);
    assert.equal(Math.abs(down.fileOffset), 0);
    assert.equal(Math.abs(down.bodyOffset), Math.min(40, firstRow.bodyOverflow));
    assert.equal(Math.abs((await press('up')).direct.delivery.bodyOffset), 0);
    const end = (await press('end')).direct.delivery;
    assert.equal(Math.abs(end.bodyOffset), end.bodyOverflow);
    assert.equal(Math.abs((await press('home')).direct.delivery.bodyOffset), 0);
    assert.equal((await press('enter')).direct.delivery.summary.files, 2);
    assert.equal((await press('space')).direct.delivery.summary.files, 0);
    assert.equal((await press('tab')).modal, 'send-roots');
    assert.ok((await press('enter')).direct.delivery.sources);
    assert.equal((await press('shift-tab')).direct.delivery.row, 0);
    assert.equal((await press('space')).direct.delivery.summary.files, 2);
    for (const modal of ['send-include', 'send-include', 'send-files', 'send-rescan', 'send-devices']) {
        assert.equal((await press('shift-tab')).modal, modal);
    }
    await press('f4');
    const preview = (await press('기')).direct.delivery;
    assert.ok(preview.choice > 0 && !preview.waiting && preview.device === null);
    await press('escape');
    const pending = (await press('기')).direct.delivery;
    assert.equal(pending.choice, null);
    assert.equal(pending.device,'device-old');
    assert.ok(pending.waiting && !pending.ready && !pending.error);
    assert.deepEqual([pending.summary.files,pending.summary.folders,pending.summary.skipped],[2,1,1]);
    const before=await request();
    await txn(409,'destinations/'+before.id,page,token);
    assert.equal((await send('new')).device,'device-new');
    await txn(409,'destinations/'+before.id,page,original);
    const stale=await request(token);
    assert.equal((await send('old')).device,'device-old');
    await txn(409,'destinations/'+stale.id,page,token);
    const first=await request();
    await txn(400,'destinations/'+first.id,{...page,parentId:'unexpected'},original);
    await txn(400,'destinations/'+first.id,{...page,entries:[entry,entry]},original);
    await api('destinations/'+first.id,{error:'destination_unavailable'});
    assert.equal((await wait(t=>t.failed)).ready,false);
    await send('refresh');
    assert.ok((await root()).more);
    await send('more');
    const changed=await request();
    assert.equal(changed.cursor,'next');
    await api('destinations/'+changed.id,{...page,revision:'r2',nextCursor:null});
    assert.equal((await wait(t=>t.failed)).ready,false);
    assert.equal((await send('send')).job,null);
    await send('refresh');
    await root();
    await send('more');
    const next=await request();
    const file={id:'paper',kind:'file',name:'한 장.pdf',size:120};
    await api('destinations/'+next.id,{...page,entries:[entry,file],nextCursor:null});
    assert.equal((await wait(t=>t.ready && !t.more)).entries,2);
    const open=async ()=>{
        assert.ok((await send('first')).waiting);
        const leaf=await request();
        assert.equal(leaf.parentId,entry.id);
        await api('destinations/'+leaf.id,{parentId:entry.id,name:entry.name,entries:[],nextCursor:null,revision:'r3'});
        assert.equal((await wait(t=>t.depth===2 && t.ready)).entries,0);
    };
    await open();
    await send('up');
    assert.equal((await root()).depth,1);
    await open();
    assert.equal((await send('clear')).ready,false);
    assert.equal((await send('all')).summary.files,2);
    assert.equal((await send('omit')).summary.files,1);
    assert.equal((await send('exclude-root')).summary.files, 0);
    assert.equal((await send('restore-root')).summary.files, 1);
    assert.equal((await send('rescan')).summary.files,2);
    assert.equal((await send('omit')).summary.files,1);
    const submitted=await send('send');
    assert.ok(submitted.job && !submitted.error && submitted.state==='queued');
    assert.equal((await press('tab')).modal, 'send-close');
    assert.equal((await press('shift-tab')).modal, 'send-done');
    const id='jobs/'+submitted.job;
    await txn(404,id,undefined,token);
    const {job,manifest}=await api(id);
    assert.equal(job.origin,'desktop-push');
    assert.equal(job.fileCount,1);
    assert.equal(job.directoryCount,1);
    assert.deepEqual(job.destination,{collectionId:entry.id,name:'내 보관함 / 단편집',revision:'r3'});
    await api(id+'/accept',{manifestId:manifest.id});
    const closed = await press('escape');
    assert.equal(closed.direct.delivery, null);
    assert.equal(closed.control, 'send-picker');
    assert.equal((await press('tab')).control, 'send-history');
    assert.equal((await press('space')).direct.historyOpen, false);
    assert.equal((await press('enter')).direct.historyOpen, true);
    const item=manifest.files[0];
    assert.equal(item.name,'B.txt');
    assert.deepEqual((await api(id+'/files/'+item.id)).bytes,readFileSync(join(dir,item.name)));
    await api(id+'/ack',{fileId:item.id});
    await api(id+'/ack',{complete:true});
    const saved=(await new ReadiveStore(home).load()).jobs.find(j=>j.id===job.id);
    assert.equal(saved.state,'completed');
    assert.deepEqual(saved.completedFileIds,[item.id]);

    await send('launch');
    await root();
    assert.equal((await press('shift-tab')).modal, 'send-start');
    await press('enter');
    const second = await wait(t => t.job && t.state === 'queued');
    assert.ok((await run('service-pointer-over-24-212')).direct.deliveryOutline);
    const firstButton = await press('tab');
    assert.equal(firstButton.modal, 'send-close');
    assert.equal(firstButton.direct.deliveryOutline, false);
    const key='jobs/'+second.job;
    const details=await api(key);
    await api(key+'/accept',{manifestId:details.manifest.id});
    const [a,b]=details.manifest.files;
    await api(key+'/files/'+a.id);
    await api(key+'/ack',{fileId:a.id});
    writeFileSync(join(dir,b.name),'replaced');
    await txn(409,key+'/files/'+b.id,undefined,original);
    assert.equal((await wait(t=>t.saved===1 && t.failedFiles===1)).state,'accepted');
    assert.equal((await send('cancel')).state,'cancelled');
    assert.equal((await api(key)).job.state,'cancelled');
    await send('close');

    assert.equal((await send('large')).summary.files,101);
    assert.equal((await root()).ready,false);
    assert.equal((await press('shift-tab')).modal, 'send-done');
    assert.equal((await press('shift-tab')).modal, 'send-large');
    assert.equal((await press('enter')).direct.delivery.large, false);
    assert.ok((await press('space')).direct.delivery.ready);
    assert.ok(!(await send('refresh')).large);
    await root();
    assert.ok((await send('confirm')).ready);
    // Lose the live snapshot, then restore exactly the same devices and jobs.
    assert.equal(home, join(source, 'readive-link'));
    const snapshot = join(home, 'state.json');
    const offline = join(home, 'state.offline');
    renameSync(snapshot, offline);
    try {
        const lost = await check(d => d.statusFailed);
        assert.ok(lost.running && lost.error && !lost.qr);
        assert.equal(lost.delivery.device, null);
        assert.equal(lost.delivery.entries, 0);
        assert.ok(!lost.delivery.large && !lost.delivery.ready && !lost.delivery.waiting);
        assert.equal((await send('send')).job, null);
    } finally {
        renameSync(offline, snapshot);
    }
    const restored = await check(d => !d.statusFailed && d.delivery.waiting);
    assert.ok(!restored.error && restored.qr);
    assert.equal(restored.delivery.device, 'device-old');
    const refreshed = await root();
    assert.ok(!refreshed.ready && !refreshed.large && !refreshed.job);
    assert.equal(refreshed.summary.files, 101);
    assert.ok((await send('confirm')).ready);
    const bulk=await send('send');
    assert.ok(bulk.job && bulk.state==='queued');
    assert.equal((await api('jobs/'+bulk.job)).job.fileCount,101);
    assert.equal((await send('cancel')).state,'cancelled');
    await send('close');
    // Check variable-height paths, keyboard scrolling and invalidation after
    // a file changes. All paths below are in the temporary server fixture.
    for (let i = 0; i < 12; i++) {
        writeFileSync(join(dir, 'series-' + i + '-' + 'volume_'.repeat(12) + '.txt'), 'chapter');
    }
    await send('launch');
    const longPage = await request();
    const folders = Array.from({ length: 9 }, (_, i) => ({
        ...entry, id: 'part-' + i, name: 'Collection '.repeat(9) + i,
    }));
    await api('destinations/' + longPage.id, { ...page, entries: folders, nextCursor: null });
    const wrapped = await wait(t => t.ready && t.fileOverflow > 0 && t.destinationOverflow > 0);
    assert.equal(wrapped.summary.files, 14);
    assert.ok(wrapped.destinationOverflow > folders.length * 36 - 188);
    assert.ok(wrapped.fileOverflow > 16 * 36 - 124);
    assert.equal((await press('tab')).modal, 'send-devices');
    assert.equal((await press('tab')).modal, 'dest-refresh');
    assert.equal((await press('tab')).direct.delivery.destinationRow, 0);
    const last = (await press('end')).direct.delivery;
    assert.equal(last.destinationOffset, last.destinationOverflow);
    const top = (await press('home')).direct.delivery;
    assert.equal(Math.abs(top.destinationOffset), 0);
    for (let i = 1; i < folders.length; i++) {
        assert.equal((await press('tab')).direct.delivery.destinationRow, i);
    }
    for (const modal of ['send-rescan', 'send-files', 'send-include', 'send-include']) {
        assert.equal((await press('tab')).modal, modal);
    }
    const firstFile = (await press('tab')).direct.delivery;
    assert.equal(firstFile.row, 0);
    assert.equal(Math.abs(firstFile.fileOffset), 0);
    const fileEnd = (await press('end')).direct.delivery;
    assert.equal(fileEnd.fileOffset, fileEnd.fileOverflow);
    assert.ok(fileEnd.lastFileBottom != null && Math.abs(fileEnd.lastFileBottom) <= 1);
    assert.equal(Math.abs((await press('home')).direct.delivery.fileOffset), 0);
    for (const modal of ['send-include', 'send-include', 'send-files', 'send-rescan']) {
        assert.equal((await press('shift-tab')).modal, modal);
    }
    for (let i = folders.length - 1; i >= 1; i--) {
        assert.equal((await press('shift-tab')).direct.delivery.destinationRow, i);
    }
    assert.equal((await press('enter')).direct.delivery.ready, false);
    const sub = await request();
    assert.equal(sub.parentId, folders[1].id);
    await api('destinations/' + sub.id, { error: 'destination_unavailable' });
    await wait(t => t.failed);
    assert.equal((await press('tab')).modal, 'send-close');
    assert.equal((await press('shift-tab')).modal, 'send-done');
    await send('up');
    await root();
    writeFileSync(join(dir, 'A.txt'), 'changed after review');
    const failed = await send('send');
    assert.ok(failed.error && failed.waiting && !failed.ready && !failed.job);
    assert.ok((await root()).ready);
    assert.ok(!(await send('rescan')).error);
    await send('close');
    assert.ok((await control('jobs')).jobs>=3);
    await control('top');
    console.log('리디브 PC 전송 · 기기 전환, 보관함 변경, 선택, 백그라운드 수신, 실패, 취소, 대량 확인 통과');
}
