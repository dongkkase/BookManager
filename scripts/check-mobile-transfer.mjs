import assert from 'node:assert/strict';
import { createHash,randomUUID } from 'node:crypto';
import { basename,dirname,join } from 'node:path';
import { mkdirSync,readFileSync,symlinkSync,writeFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { ReadiveStore } from '../backup/legacy2/electron/readive/store.js';
import { openFrozenAsset } from '../backup/legacy2/electron/readive/manifest.js';
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');

export async function checkMobileTransfer({source,folder,root,library,original,home,txn,token}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && dirname(source)===dirname(folder));
    const dir=join(folder,'Request');
    const nested=join(dir,'Nested');
    mkdirSync(nested,{recursive:true});
    mkdirSync(join(dir,'Empty'));
    const text=Buffer.from('해가 뜨고 파도가 밀려온다.');
    const pdf=readFileSync(join(root,'examples/books/01 Coast.pdf'));
    writeFileSync(join(dir,'Part 2.txt'),text);
    const pdfPath=join(nested,'Paper.pdf');
    writeFileSync(pdfPath,pdf);
    writeFileSync(join(dir,'unsupported.tmp'),'skip');
    symlinkSync(pdfPath,join(dir,'link.pdf'));
    const cover=readFileSync(join(source,'thumbnails/preview.png'));
    const cache=join(source,'text-thumbnails');
    mkdirSync(cache,{recursive:true});
    const image=join(cache,'text.png');
    writeFileSync(image,cover);
    const metadata={Title:'임시 텍스트',Writer:'검사 작가'};
    library.getConnection().prepare('INSERT INTO text_metadata(content_hash,metadata_json,record_json,cover_path,updated_at) VALUES (?,?,?,?,?)')
        .run(hash(text),JSON.stringify(metadata),'{}',image,new Date().toISOString());
    const api=(path,body)=>txn(200,path,body,original);
    const listing=await api('libraries');
    const base='libraries/'+listing.libraries[0].id+'/';
    const route=id=>base+'preparations/'+id;
    const ready=async path=>{
        for (let i=0;i<150;i++) {
            const data=await api(path,path.includes('/resolve/') ? {} : undefined);
            if (data.state==='scanning') {await delay(25);continue;}
            assert.equal(data.state,'ready',data.error);
            return data;
        }
        throw new Error('transfer did not become ready');
    };
    const begin=async (paths,version=1)=>{
        const scanId=randomUUID();
        const body={paths,scanId,manifestVersion:version};
        const response=await api(base+'prepare',body);
        assert.equal(response.scanId,scanId);
        assert.deepEqual(await api(base+'prepare',body),response);
        const result=await ready(route(scanId));
        return {...result,scanId};
    };
    const cancelled=randomUUID();
    await api(route(cancelled)+'/cancel',{});
    await api(base+'prepare',{scanId:cancelled,paths:['Request']});
    assert.equal((await api(route(cancelled))).error,'scan_cancelled');
    await txn(400,base+'prepare',{paths:['../catalog']},original);
    const one=await begin(['Request','Request/Nested/Paper.pdf']);
    const id='jobs/'+one.job.id;
    const manifest=one.manifest;
    assert.equal(manifest.version,1);
    assert.equal(one.job.origin,'mobile-browse');
    assert.equal(one.job.fileCount,2);
    assert.equal(one.job.directoryCount,3);
    assert.equal(one.job.state,'queued');
    assert.equal(manifest.totalBytes,text.length+pdf.length+cover.length+Buffer.byteLength(JSON.stringify(metadata)));
    const a=manifest.files.find(i=>i.format==='txt');
    const b=manifest.files.find(i=>i.format==='pdf');
    assert.equal(a.sha256,hash(text));
    assert.deepEqual(a.metadata,metadata);
    assert.equal(a.cover.sha256,hash(cover));
    assert.equal(b.sha256,hash(pdf));
    assert.equal(b.relativePath,'Request/Nested/Paper.pdf');
    assert.equal(b.parentId,manifest.directories.find(d=>d.name==='Nested').id);
    assert.equal((await begin(['Request'])).job.id,one.job.id);
    await txn(409,base+'prepare',{paths:['Request'],scanId:one.scanId},original);
    await txn(404,id,undefined,token);
    await txn(409,id+'/files/'+a.id,undefined,original);
    await txn(409,id+'/accept',{manifestId:'other'},original);
    await api(id+'/accept',{manifestId:manifest.id});
    assert.deepEqual((await api(id+'/covers/'+a.id)).bytes,cover);
    assert.deepEqual((await api(id+'/files/'+a.id)).bytes,text);
    await api(id+'/ack',{fileId:a.id});
    await api(id+'/ack',{fileId:a.id});
    await txn(409,id+'/ack',{complete:true},original);
    const partial=(await api(id)).job;
    assert.deepEqual(partial.completedFileIds,[a.id]);
    assert.equal(partial.state,'accepted');
    assert.deepEqual((await txn(206,id+'/files/'+b.id,undefined,original,{Range:'bytes=0-16'})).bytes,pdf.subarray(0,17));
    await api(id+'/ack',{fileId:b.id});
    await api(id+'/ack',{complete:true});
    assert.equal((await api(id)).job.state,'completed');
    const legacy=await new ReadiveStore(home).load();
    const saved=legacy.jobs.find(j=>j.id===one.job.id);
    for (const asset of Object.values(saved.assets)) {
        const handle=await openFrozenAsset(asset);
        try {assert.equal(hash(await handle.readFile()),asset.sha256);} finally {await handle.close();}
    }
    assert.equal(legacy.items[hash(text)].itemId,a.itemId);
    assert.deepEqual(legacy.items[hash(pdf)].deviceIds,['device-old']);
    const two=await begin(['Request/Nested/Paper.pdf'],2);
    const second=two.manifest.files[0];
    const key='jobs/'+two.job.id;
    assert.ok(!second.sha256 && !second.itemId && second.sourceVersion);
    assert.equal(second.id,b.id);
    await api(key+'/accept',{manifestId:two.manifest.id});
    await txn(409,key+'/files/'+second.id,undefined,original);
    await txn(409,key+'/ack',{fileId:second.id},original);
    const resolved=await ready(key+'/resolve/'+second.id);
    assert.equal(resolved.sourceVersion,second.sourceVersion);
    assert.equal(resolved.file.itemId,b.itemId);
    assert.equal(resolved.file.sha256,hash(pdf));
    assert.deepEqual((await api(key+'/files/'+second.id)).bytes,pdf);
    await api(route(two.scanId)+'/cancel',{});
    await txn(409,key+'/files/'+second.id,undefined,original);
    const three=await begin(['Request/Nested/Paper.pdf']);
    writeFileSync(pdfPath,'different content');
    await txn(409,'jobs/'+three.job.id+'/accept',{manifestId:three.manifest.id},original);
    await api('jobs/'+three.job.id+'/cancel',{});
    assert.equal((await api('jobs/'+three.job.id)).job.state,'cancelled');
    const many=await begin(['Direct/More'],2);
    const large='jobs/'+many.job.id;
    await txn(409,large+'/accept',{manifestId:many.manifest.id},original);
    await api(large+'/accept',{manifestId:many.manifest.id,largeConfirmed:true});
    await api(large+'/cancel',{});
    console.log('모바일 요청 · 중복과 제외, TXT 책 정보·표지, 두 전송 형식, 대용량 확인과 수신·취소 및 기존 앱의 원본 검증을 확인했습니다.');
}
