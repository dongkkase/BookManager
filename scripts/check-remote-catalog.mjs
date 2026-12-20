// Compare the same temporary catalog with the original in-process dispatcher.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { copyFileSync,mkdirSync,readFileSync,statSync,symlinkSync,writeFileSync } from 'node:fs';
import { ReadiveService } from '../backup/legacy2/electron/readive/service.js';

export async function checkRemoteCatalog({source,folder,root,library,original,home,txn,config,token}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && dirname(source)===dirname(folder));
    const here = join(folder,'Direct');
    const many = join(here,'More');
    const book = join(here,'Book 11.pdf');
    const unsafe = join(here,'Reference.pdf');
    const cache = join(source,'thumbnails');
    mkdirSync(many,{recursive:true});
    mkdirSync(cache,{recursive:true});
    copyFileSync(join(root,'examples/books/01 Coast.pdf'),book);
    const other = join(here,'2.pdf');
    copyFileSync(book,other);
    for (let i=1;i<=202;i++) writeFileSync(join(many,i+'.txt'),'sample');
    symlinkSync(book,unsafe);
    writeFileSync(join(here,'Thumbs.db'),'ignored');
    const thumbnail = join(cache,'preview.png');
    const bytes = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=','base64');
    writeFileSync(thumbnail,bytes);
    const {size,mtimeMs} = statSync(book);
    await library.upsertFileInfo({path:book,size,mtime:mtimeMs,title:'예제: 바다',writer:'가상 작가',
        publisher:'독서출판',genre:'단편',tags:'해안 | 바람',summary:'서재 미리보기',publish_date:'2021-04-05',thumb_path:thumbnail});
    const fake = {name:'local',address:'192.168.43.5',netmask:'255.255.255.0'};
    const previous = new ReadiveService({directory:home,getLibraryDb:()=>library,getConfig:config,
        getRegisteredLibraries:()=>config().libraries,interfaces:()=>[fake],serverName:'temp'});
    previous.localInterface=fake;
    const originalApi = async (path,body) => {
        const [p,q]=path.split('?');
        return (await previous.dispatch({method:body ? 'POST':'GET',pathname:'/readive/v1/'+p,query:new URLSearchParams(q),
            body,token:original,localAddress:fake.address,remoteAddress:'192.168.43.6'})).json;
    };
    const api=(route,body)=>txn(200,route,body,original);
    const listing = await api('libraries');
    assert.deepEqual(listing,await originalApi('libraries'));
    assert.equal(listing.libraries.length,6);
    const [physical,recent] = listing.libraries;
    const base='libraries/'+physical.id+'/';
    const remote='libraries/'+recent.id+'/';
    const preview=base+'preview';
    const file={path:'Direct/Book 11.pdf'};
    const routes=[base+'entries?path=Direct',base+'entries?path=Direct%2FMore'];
    for (const route of routes) {
        const current = await api(route);
        const prior = await originalApi(route);
        assert.deepEqual(current.entries,prior.entries);
        assert.equal(Boolean(current.nextCursor),Boolean(prior.nextCursor));
    }
    const recording = join(folder,'Clip.wav');
    copyFileSync(join(root,'backup/legacy2/src/sounds/Default.wav'),recording);
    const audio = statSync(recording);
    await library.upsertFileInfo({path:recording,size:audio.size,mtime:audio.mtimeMs,title:'Recording'});
    await library.upsertReadingState(recording,{format:'audio',positionSeconds:0.1,durationSeconds:1,status:'reading'});
    const history = await api(remote+'entries');
    const prior = await originalApi(remote+'entries');
    assert.deepEqual(history.entries.map(i=>i.id),prior.entries.map(i=>i.id));
    assert.ok(history.entries.some(i=>i.name==='Clip.wav' && i.format==='wav'));
    if (history.entries.length) {
        const path = history.entries[0].relativePath;
        const preview = remote+'preview';
        assert.deepEqual((await api(preview,{path})).metadata,(await originalApi(preview,{path})).metadata);
    }
    await txn(404,remote+'tag-search',{path:''},original);
    for (const filter of [undefined,{match:'all',genres:['단편'],tags:['해안'],years:['2021']},
        {match:'any',genres:[],tags:['가상'],publishers:['독서출판']}]) {
        const body = {path:'Direct',filter};
        assert.deepEqual(await api(base+'tag-search',body),await originalApi(base+'tag-search',body));
    }
    const first = await api(routes[1]);
    assert.equal(first.entries.length,200);
    const next = routes[1]+'&cursor='+encodeURIComponent(first.nextCursor);
    assert.deepEqual((await api(next)).entries.map(e=>e.name),['201.txt','202.txt']);
    await txn(400,next+'b',undefined,original);
    await txn(400,base+'entries?path=Direct&path=Direct',undefined,original);
    writeFileSync(join(many,'new.txt'),'sample');
    await txn(409,next,undefined,original);
    await txn(400,preview,{path:'../catalog/state.json'},original);
    await txn(409,preview,{path:'Direct/Reference.pdf'},original);
    for (const body of [file,{path:'Direct'}]) {
        const current = await api(preview,body);
        const old = await originalApi(preview,body);
        assert.deepEqual(current.metadata,old.metadata);
        assert.deepEqual(current.thumbnail,old.thumbnail);
        assert.equal(current.thumbnail.byteLength,bytes.length);
        assert.match(current.sourceVersion,/^[a-f0-9]{64}$/);
    }
    const before=(await api(preview,file)).sourceVersion;
    writeFileSync(thumbnail,Buffer.concat([bytes,Buffer.from('suffix')]));
    assert.notEqual((await api(preview,file)).sourceVersion,before);
    const opened = await api(base+'read',file);
    const priorRead=await originalApi(base+'read',file);
    for (const k of ['size','name','format']) assert.equal(opened[k],priorRead[k]);
    previous.readers.clear();
    const reader = 'readers/'+opened.id;
    const content = reader+'/content';
    const partial = await txn(206,content,undefined,original,{Range:'bytes=2-30'});
    assert.deepEqual(partial.bytes,readFileSync(book).subarray(2,31));
    assert.equal(partial.headers.etag,'"'+opened.sourceVersion+'"');
    await txn(409,content,undefined,token);
    await txn(416,content,undefined,original,{Range:'bytes=0-99999999999'});
    assert.deepEqual((await api(content)).bytes,readFileSync(book));
    await api(reader+'/close',{});
    await txn(409,content,undefined,original);
    const stale = await api(base+'read',file);
    writeFileSync(book,'changed');
    await txn(409,'readers/'+stale.id+'/content',undefined,original);
    assert.equal((await api(preview,file)).metadata,null);
    const active=await api(base+'read',{path:'Direct/2.pdf'});
    const current=config();
    writeFileSync(join(source,'config.json'),JSON.stringify({...current,libraries:[],library_entries:[]}));
    await txn(409,'readers/'+active.id+'/content',undefined,original);
    assert.ok(!(await api('libraries')).libraries.some(r=>r.id===physical.id));
    writeFileSync(join(source,'config.json'),JSON.stringify(current));
    console.log('모바일 탐색 · 동일 서재의 ID·목록·태그·표지·메타데이터·이어 보기, 구간·변경·기기와 등록 범위를 확인했습니다.');
}
