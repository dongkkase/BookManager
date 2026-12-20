import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { exchangeReading, getImportedReadingState } from '../backup/legacy2/electron/readive/reading.js';

export async function checkReadingPositions({a,first,source,original,token,library,api,load,txn,config,make}) {
    const db=library.getConnection();
    const {itemId,sha256:contentHash}=a;
    const deviceId='device-old';
    const signature={itemId,contentHash,deviceId,revision:1};
    const updatedAt='2025-01-01T12:13:14.567Z';
    const locator={kind:'text-offset',sourceOffset:211,normalizedPosition:0.4,pageCount:101};
    const record={...signature,updatedAt,lastReadAt:null,readStatus:'reading',locator};
    const query=(records=[],knownReadings=[])=>({itemIds:[itemId],records,knownReadings});
    const send=(records,known)=>api('reading',query(records,known));
    const row=path=>db.prepare('SELECT * FROM reading_states WHERE file_path=?').get(library.normalizeFilePath(path));
    const saved=()=>row(first.path);
    const empty={records:[],acknowledged:[]};
    assert.deepEqual(await send(),empty);
    await txn(401,'reading',query());
    for (const patch of [{updatedAt:new Date(Date.now()+400000).toISOString()},{deviceId:'other-id'},{revision:0},
        {readStatus:'other'},{locator:{kind:'page'}},{locator:{...locator,sourceOffset:1.5}},{locator:{...locator,privatePath:'x'}}]){
        await txn(400,'reading',query([record,{...record,...patch}]),original);
    }
    await txn(400,'reading',query([],[signature,signature]),original);
    await txn(403,'reading',query([{...record,contentHash:'f'.repeat(64)}]),original);
    await txn(403,'reading',query([],[{...signature,itemId:'unshared'}]),original);
    const phone={...record,deviceId:'device-new'};
    assert.deepEqual(await txn(200,'reading',query([phone]),token),empty);
    assert.equal(saved(),undefined);
    const initial=await send([record]);
    assert.deepEqual(initial,{records:[record],acknowledged:[signature]});
    assert.deepEqual([saved().page_index,saved().page_count,saved().scroll_percent,saved().revision],[40,101,40,1]);
    assert.deepEqual(JSON.parse(saved().locator_json),locator);
    const imported=await getImportedReadingState(await load(),first.path,library);
    assert.equal(imported.locator.sourceOffset,211);
    assert.equal(imported.lastReadAt,updatedAt);
    assert.deepEqual(await send([record]),initial);
    assert.equal(saved().revision,1);
    assert.deepEqual(await send([],[signature]),empty);

    const completed=await library.upsertReadingState(first.path,{format:'text',pageIndex:100,pageCount:101,status:'completed',
        locator:{kind:'normalized',normalizedPosition:1,nativeAnchor:[0,300],nativeAddedCover:true}});
    const prior=await load();
    const local=await send();
    assert.deepEqual(local.records,await exchangeReading(prior,{id:deviceId},[],library,[itemId]));
    const [pc]=local.records;
    assert.deepEqual(pc.locator,{kind:'normalized',normalizedPosition:1});
    assert.equal(pc.deviceId,a.serverId);
    assert.equal(pc.readStatus,'completed');
    assert.equal(pc.revision,completed.revision);
    const old={...record,revision:2};
    const stale=await send([old]);
    assert.deepEqual(stale.records,[pc]);
    assert.deepEqual(stale.acknowledged,[{...signature,revision:2}]);
    assert.deepEqual((await send([record])).acknowledged,[]);
    assert.equal(saved().status,'completed');

    assert.deepEqual(await txn(200,'opds-bind',first,token),a);
    const changed={...phone,readStatus:'unread',updatedAt:new Date(Date.now()+1000).toISOString(),
        locator:{kind:'normalized',normalizedPosition:0}};
    const reset=await txn(200,'reading',query([changed]),token);
    assert.deepEqual(reset.records,[changed]);
    assert.equal(saved().status,'unread');
    assert.equal(saved().page_index,0);
    assert.equal(saved().page_count,101);
    assert.deepEqual((await send()).records,[changed]);
    const match=await load();
    assert.equal(match.appliedReadings[itemId].localRevision,saved().revision);
    const later={...old,revision:3,updatedAt:new Date(Date.now()+3000).toISOString(),readStatus:'completed',
        locator:{kind:'normalized',normalizedPosition:1}};
    const cfg=config();
    writeFileSync(join(source,'config.json'),JSON.stringify({...cfg,libraries:[],library_entries:[]}));
    assert.deepEqual((await send([later])).records,[later]);
    assert.equal(saved().status,'unread');
    writeFileSync(join(source,'config.json'),JSON.stringify(cfg));
    assert.deepEqual((await send()).records,[later]);
    assert.equal(saved().status,'completed');
    const count=()=>db.prepare('SELECT COUNT(*) n FROM reading_completions WHERE path=?').get(saved().file_path).n;
    assert.equal(count(),1);
    const revision=saved().revision;
    await send([later]);
    assert.equal(saved().revision,revision);
    assert.equal(count(),1);

    for (const [name,info,expected] of [
        ['Novel.epub',{kind:'epub-text',sourceOffset:105,sectionHref:'Text/c2.xhtml',normalizedPosition:0.125},'epub'],
        ['Pages.pdf',{kind:'page',pageIndex:4,pageCount:10},'pdf'],
        ['Chapters.mp3',{kind:'audio-time',positionSeconds:36.75,durationSeconds:245},'audio'],
    ]) {
        const file=await make(name,'sample content '+name);
        const item=await api('opds-bind',file);
        const value={...record,contentHash:item.sha256,itemId:item.itemId,locator:info};
        const response=await api('reading',{itemIds:[item.itemId],records:[value]});
        assert.deepEqual(response.records,[value]);
        const result=row(file.path);
        assert.deepEqual(JSON.parse(result.locator_json),info);
        assert.equal(result.format,expected);
        assert.equal(result.page_index,info.pageIndex||0);
        assert.equal(result.position_seconds,info.positionSeconds||0);
        assert.equal(result.duration_seconds,info.durationSeconds||0);
        assert.deepEqual((await getImportedReadingState(await load(),file.path,library)).locator,info);
    }

    const replacement='Different text';
    writeFileSync(first.path,replacement);
    const newHash=createHash('sha256').update(replacement).digest('hex');
    const bound=await api('opds-bind',{path:first.path,size:Buffer.byteLength(replacement),sha256:newHash});
    assert.notEqual(bound.itemId,itemId);
    assert.deepEqual(await api('reading',{itemIds:[bound.itemId],records:[]}),empty);
    await send([{...later,readStatus:'unread',revision:4}]);
    assert.equal(saved().revision,revision);
    console.log('읽기 기록 · 기존 DB 왕복, 이전 버전, 재등록, 완독·미읽음, 책 교체, EPUB·PDF·TXT·오디오 위치 통과');
}
