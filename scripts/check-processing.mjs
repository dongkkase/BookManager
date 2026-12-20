// Use a private subdirectory inside the temporary interop library.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { copyFileSync,existsSync,mkdirSync,readFileSync,readdirSync,writeFileSync } from 'node:fs';

export async function checkProcessing({source,folder,config,step,root}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    assert.equal(folder,join(dirname(source),'books'));
    const dir=join(folder,'WorkLog');
    mkdirSync(dir);
    const run=async op=>(await step('organize-'+op)).work;
    const pref=async op=>(await run('work-prefs-'+op)).prefs;
    const old=config();
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    const {default:Zip}=await import('../backup/legacy2/node_modules/adm-zip/adm-zip.js');
    const log=join(dir,'BookManager.operations.bmlog');
    const read=()=>readFileSync(log,'utf8');
    const img=readFileSync(join(root,'assets/books.png'));
    const original=Buffer.from('본문에는 따로 적은 원문이 있습니다.');
    writeFileSync(join(dir,'Ledger.txt'),original);
    for (const ext of ['pdf','epub']) {
        const books=join(root,'examples/books');
        copyFileSync(join(books,readdirSync(books).find(f=>f.endsWith('.'+ext))),join(dir,'Notes.'+ext));
    }
    for (const letter of 'ABCD') {
        const zip=new Zip();
        zip.addFile('First.png',img);
        zip.addFile('ComicInfo.xml',Buffer.from('<ComicInfo><Title>Before</Title></ComicInfo>'));
        zip.writeZip(join(dir,letter+'.cbz'));
    }
    const pathD=join(dir,'D.cbz');
    const bytesD=readFileSync(pathD);
    write({...old,pass_skip_meta:false,keep_internal_name:true,img_quality:100,webp_conversion:false,backup_on:true,
        target_format:'none',flatten_folders:false,file_processing_log_enabled:false,file_processing_log_detailed:true,
        hardware_acceleration:true,renamer_archive_compression:'auto',renamer_default_cap_opt:false,renamer_default_exif_opt:false});
    try {
        const beforeDrop=await run('work-log-org');
        // FileDrop does not switch GPUI out of keyboard modality.
        await run('key-escape');
        await run('gesture-over-sharing');
        await new Promise(resolve=>setTimeout(resolve,420));
        const rejected=await run('gesture-end-sharing');
        assert.equal(rejected.tab,'organizer');
        assert.deepEqual(rejected.delivery,[beforeDrop.delivery[0]+1,null,false]);
        assert.deepEqual(rejected.queues,beforeDrop.queues);
        await run('gesture-over-renamer');
        await new Promise(resolve=>setTimeout(resolve,420));
        const hovered=await run('work-log-hover');
        assert.equal(hovered.tab,'renamer');
        assert.ok(hovered.dragging);
        assert.deepEqual(hovered.queues,beforeDrop.queues);
        const delivered=await run('gesture-end-renamer');
        assert.deepEqual(delivered.delivery,[rejected.delivery[0]+1,'renamer',false]);
        assert.equal(delivered.menu,'None');
        assert.equal(delivered.queues[1][0],beforeDrop.queues[1][0]+1);
        assert.equal(delivered.queues[1][3],0);
        assert.ok(!delivered.dragging);
        await run('work-log-ren');
        await run('work-log-meta');
        assert.ok((await run('work-log-fields')).metadata.draft);
        await run('work-guide-about');
        await run('work-guide-pages');
        const guarded=await run('work-guide-rename');
        assert.equal(guarded.tab,'metadata');
        assert.ok(guarded.guide.blocked && guarded.guide.dialog && guarded.metadata.draft);
        assert.ok((await run('key-escape')).metadata.draft);
        assert.deepEqual((await pref('open')).counts,[1,3,4]);
        const initial=await pref('processing');
        assert.ok(initial.detail && !initial.logging && !initial.pass && initial.backup);
        assert.equal((await pref('low')).quality,1);
        assert.equal((await pref('high')).quality,100);
        assert.ok((await pref('detail')).detail);
        assert.ok((await pref('log')).logging);
        assert.ok(!(await pref('detail')).detail);
        await pref('accel');
        const applied=await pref('apply');
        assert.ok(!applied.error && !applied.dirty && !applied.accel && applied.reset===null);
        assert.equal(config().hardware_acceleration,false);
        assert.deepEqual(applied.counts,[1,3,4]);
        assert.ok(!existsSync(log));
        for (const op of ['quality','webp','format']) {
            await pref(op);
            assert.equal((await pref('apply')).reset,false);
            const cancelled=await pref(op==='webp'?'escape':'enter');
            assert.ok(cancelled.open && cancelled.reset===null && cancelled.dirty);
            assert.deepEqual(cancelled.counts,[1,3,4]);
            await pref('read');
        }
        await pref('quality');
        await pref('apply');
        assert.equal((await pref('right')).reset,true);
        write({...config(),img_quality:91});
        const conflict=await pref('enter');
        assert.ok(conflict.error && conflict.dirty);
        assert.deepEqual(conflict.counts,[1,3,4]);
        await pref('read');
        await pref('high');
        await pref('apply');
        await pref('tab');
        const saved=await pref('enter');
        assert.ok(saved.open && !saved.dirty && !saved.error);
        assert.equal(config().img_quality,100);
        assert.deepEqual(saved.counts,[0,0,0]);
        await pref('cancel');
        assert.ok(!(await run('work-meta')).metadata.draft);
        assert.ok(!existsSync(log));
        const rename=async (change,expected)=>{
            await run('work-log-ren');
            if (change) await run('work-log-change');
            await run('ren-confirm');
            const result=await run('enter');
            assert.equal(result.menu,'ArchiveDone');
            assert.equal(result.log.focus,'Close');
            assert.deepEqual(result.log.counts,expected);
            assert.equal(result.log.next??0,result.forward);
            return result.forward;
        };
        assert.equal(await rename(true,[1,2,0]),1);
        assert.deepEqual((await run('ren-next')).metadataOrder,[1]);
        const compact=read();
        assert.equal(compact.match(/이미지 압축 품질 설정: 100%/g)?.length,3);
        assert.equal(compact.match(/· 유지/g)?.length,2);
        assert.ok(!compact.includes('"custom_text"') && !compact.includes(dir));
        assert.ok(existsSync(join(dir,'bak','A.cbz')) && !existsSync(join(dir,'bak','B.cbz')));
        assert.equal(await rename(false,[0,3,0]),0);
        assert.equal((await run('ren-next')).menu,'ArchiveDone');
        await run('key-escape');
        await pref('open');
        await pref('processing');
        await pref('pass');
        await pref('detail');
        await pref('apply');
        await pref('cancel');
        assert.ok(config().pass_skip_meta && config().file_processing_log_detailed);
        assert.equal(await rename(false,[0,3,0]),3);
        assert.deepEqual((await run('ren-next')).metadataOrder,[0,1,2]);
        write({...config(),renamer_archive_compression:'maximum'});
        await pref('open');
        await pref('accel');
        await pref('apply');
        await pref('cancel');
        await run('work-log-org');
        await run('org-confirm');
        assert.equal((await run('enter')).menu,'OrgDone');
        assert.deepEqual(readFileSync(pathD),bytesD);
        assert.ok(!existsSync(join(dir,'bak','D.cbz')));
        assert.ok(read().includes('압축 파일 구조 정리 · D.cbz · 유지'));
        assert.ok(!read().includes('"renamer_archive_compression":"maximum"'));
        await run('key-escape');
        await run('work-log-meta');
        await run('work-log-fields');
        await run('key-meta-batch');
        const savedLog=await run('enter');
        assert.deepEqual(savedLog.metadata.result,[4,0,0,0]);
        assert.deepEqual(savedLog.log.counts,[4,0,0]);
        assert.equal(savedLog.log.next,null);
        await run('enter');
        const detailed=read();
        assert.ok(detailed.startsWith(compact));
        assert.ok(!detailed.includes(original.toString()));
        assert.deepEqual(readFileSync(join(dir,'Ledger.txt')),original);
        assert.equal(detailed.match(/메타데이터 저장/g)?.length,4);
        for (let i=0;i<4;++i) assert.ok(detailed.includes('편집 제목 '+i));
        assert.ok(detailed.includes('"Before" → "편집 제목 1"') && detailed.includes('긴 설명\\n두 번째'));
        await pref('open');
        await pref('processing');
        await pref('log');
        await pref('apply');
        await pref('cancel');
        assert.ok(!config().file_processing_log_enabled && config().file_processing_log_detailed);
        // Maximum compression rewrites every archive, even without page edits.
        assert.equal(await rename(false,[3,0,0]),3);
        assert.equal(read(),detailed);
        await run('key-escape');
        console.log('파일 설정 · 세 목록 초기화의 취소·충돌·적용, 인계 순서, 압축 수준과 기록 범위를 확인했습니다.');
    } finally {
        write(old);
    }
}
