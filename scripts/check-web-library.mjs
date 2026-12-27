// Only the temporary catalog created by check-interop is accepted here.
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, basename, dirname } from 'node:path';
import Zip from '../backup/legacy2/node_modules/adm-zip/adm-zip.js';
import { buildWebApp } from '../backup/legacy2/electron/servers/webServer.js';

export async function checkWebLibrary({webPort,source,folder,root,library,archived,config}) {
    assert.ok(basename(dirname(folder)).startsWith('bm-interop-') && dirname(folder) === dirname(source));
    const shared = join(folder,'Browser');
    mkdirSync(shared);
    const pdf = join(shared,'1.pdf');
    const epub = join(shared,'2.epub');
    const comic = join(shared,'3.cbz');
    const text = join(shared,'4.txt');
    const wave = join(shared,'5.wav');
    const song = join(shared,'6.wav');
    copyFileSync(join(root,'examples/books/01 Coast.pdf'),pdf);
    copyFileSync(join(root,'examples/typography/방파제의 작은 기록.epub'),epub);
    const sample = new Zip();
    const cover = readFileSync(join(root,'assets/app.png'));
    sample.addFile('00.png',cover);
    sample.addFile('10.png',cover);
    sample.addFile('ComicInfo.xml',Buffer.from('<ComicInfo><ReadingDirection>rtl</ReadingDirection></ComicInfo>'));
    writeFileSync(comic,sample.toBuffer());
    writeFileSync(text,'바다를 걷는 시간\n두 번째 줄');
    const data = Buffer.alloc(44+32000);
    data.write('RIFF');
    data.writeUInt32LE(data.length-8,4);
    data.write('WAVEfmt ',8);
    data.writeUInt32LE(16,16);
    data.writeUInt16LE(1,20);
    data.writeUInt16LE(1,22);
    data.writeUInt32LE(16000,24);
    data.writeUInt32LE(32000,28);
    data.writeUInt16LE(2,32);
    data.writeUInt16LE(16,34);
    data.write('data',36);
    data.writeUInt32LE(32000,40);
    writeFileSync(wave,data);
    writeFileSync(song,data);
    const files = [pdf,epub,comic,text,wave,song];
    for (const [i,path] of files.entries()) {
        const stat = statSync(path);
        await library.upsertFileInfo({path,title:'Example ' + i,size:stat.size,mtime:stat.mtimeMs,writer:'Example author',
            has_metadata:1,publisher:'Browser test',tags:'shared-example',summary:'Local browser fixture'});
    }
    const base = 'http://127.0.0.1:' + webPort;
    const get = async (url,status=200,options={}) => {
        const res = await fetch(base + url,{...options,headers:{Connection:'close',...options.headers},signal:AbortSignal.timeout(12000)});
        assert.equal(res.status,status,url.split('?')[0]);
        return res;
    };
    const payload = async url => (await get(url)).json();
    const binary = async (url,...args) => Buffer.from(await (await get(url,...args)).arrayBuffer());
    const open = async path => payload('/api/viewer/session?file=' + encodeURIComponent(path));
    const route = '/api/list?dir=' + encodeURIComponent(shared);
    const legacy = buildWebApp(config,{dbPath:join(source,'library.db')}).listen(0,'127.0.0.1');
    try {
        await once(legacy,'listening');
        const old = async path => {
            const res = await fetch('http://127.0.0.1:' + legacy.address().port + path,{headers:{Connection:'close'},signal:AbortSignal.timeout(8000)});
            assert.equal(res.status,200);
            return res.json();
        };
        for (const url of ['/','/favicon.ico','/assets/web-library.css','/assets/web-library.js']) {
            const original = await fetch('http://127.0.0.1:' + legacy.address().port + url,{headers:{Connection:'close'}});
            const current = await binary(url);
            assert.ok(current.equals(Buffer.from(await original.arrayBuffer())),url);
        }
        const compare = data => data.files.map(({name,size,writer,title,viewable})=>({name,size,writer,title,viewable}));
        const before = await old(route);
        const after = await payload(route);
        assert.deepEqual(compare(after),compare(before));
        assert.equal(after.parent_dir,folder);
        assert.equal(after.page.total,6);
        const first = await payload(route + '&limit=2');
        assert.ok(first.page.has_more && first.page.next_offset===2);
        assert.deepEqual([...first.files,...(await payload(route + '&offset=2')).files],after.files);
        for (const path of files) {
            const prior = await old('/api/viewer/session?file=' + encodeURIComponent(path));
            const session = await open(path);
            for (const key of ['fileName','type','extension','adjacent','webViewer']) assert.deepEqual(session[key],prior[key],key);
        }
        const meta = await payload('/api/file-meta?file=' + encodeURIComponent(pdf));
        assert.equal(meta.writer,'Example author');
        assert.equal((await payload('/api/folder-meta?dir=' + encodeURIComponent(shared))).publisher,'Browser test');
        const search = await payload('/api/search?q=shared-example');
        assert.equal(search.files.length,6);
        assert.match(await (await get(after.files[0].viewer_url)).text(),/\/assets\/index-/);
    } finally {
        legacy.closeAllConnections?.();
        await new Promise(resolve => legacy.close(resolve));
    }
    const pdfSession = await open(pdf);
    const pdfData = await payload('/api/viewer/document-data/' + pdfSession.id);
    const start = await binary(pdfData.documentUrl,206,{headers:{Range:'bytes=0-3'}});
    assert.equal(start.toString(),'%PDF');
    assert.equal((await payload('/api/viewer/adjacent/' + pdfSession.id + '?direction=1')).session.type,'epub');
    const epubSession = await open(epub);
    const book = await payload('/api/viewer/epub/' + epubSession.id);
    assert.ok(book.chapters.length>=2 && book.toc.length>0);
    assert.ok(book.chapters.every(c=>c.original.html));
    const resources = Object.assign({},...book.chapters.map(c=>c.original.resourceUrls));
    for (const key of ['O/images/map.svg','O/images/harbor.svg','O/fonts/regular.ttf','O/fonts/bold.ttf']) {
        assert.ok(resources[key],key);
        assert.ok((await binary(resources[key])).length>0,key);
    }
    await get('/api/viewer/epub-asset/' + epubSession.id + '?asset=..%2Fconfig.json',404);
    await get('/api/viewer/epub-asset/' + pdfSession.id + '?asset=O%2Fimages%2Fmap.svg',404);
    const comicSession = await open(comic);
    const pages = await payload('/api/viewer/comic-pages/' + comicSession.id);
    assert.equal(pages.readingDirection,'rtl');
    assert.equal(pages.pages.length,2);
    assert.ok((await binary(pages.pages[1].pageUrl)).equals(cover));
    assert.ok((await binary('/api/thumbnail?file=' + encodeURIComponent(comic))).equals(cover));
    const textSession = await open(text);
    assert.equal((await payload('/api/viewer/text/' + textSession.id)).text,readFileSync(text,'utf8'));
    const audio = await open(wave);
    const sound = await payload('/api/viewer/audio-data/' + audio.id);
    assert.equal(sound.metadata.durationSeconds,1);
    assert.equal((await payload('/api/viewer/audio-queue/' + audio.id)).items.length,2);
    assert.equal((await payload('/api/viewer/audio-queue-item/' + audio.id + '?fileName=6.wav')).session.fileName,'6.wav');
    assert.equal((await binary(sound.documentUrl,206,{headers:{Range:'bytes=0-3'}})).toString(),'RIFF');
    const zip = new Zip(await binary('/api/folder-zip?dir=' + encodeURIComponent(shared)));
    assert.deepEqual(zip.getEntries().map(i=>i.entryName).sort(),files.map(i=>basename(i)));
    assert.ok(zip.readFile('2.epub').equals(readFileSync(epub)));
    await get('/api/download?file=' + encodeURIComponent(join(source,'config.json')),404);
    await get('/api/list?dir=' + encodeURIComponent(source),404);
    await get('/api/list',405,{method:'POST'});
    await get('/assets/secrets.env',404);
    if (process.env.BM_WEB_CHECK==='1') {
        const { spawn } = await import('node:child_process');
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        for (const test of ['5.wav','library','1.pdf','2.epub','3.cbz','4.txt']) {
            const browser = spawn(archived,['--user-data-dir=' + join(dirname(folder),'browser-profile'),
                join(root,'scripts/check-browser.cjs'),base,shared],{env:{...env,BM_TEST_READER:test},stdio:'inherit',timeout:30000});
            const [code,signal] = await once(browser,'exit');
            assert.equal(code,0,test + ' ' + (signal || code));
        }
        console.log('웹 클라이언트 · 폴더 이동과 다섯 뷰어의 실제 브라우저 요청을 확인했습니다.');
    }
    writeFileSync(text,'changed');
    await get('/api/viewer/text/' + textSession.id,404);
    console.log('웹 서재 · 기존 웹 화면과 목록을 비교하고 검색·상세·폴더 ZIP·PDF·EPUB·만화·텍스트·오디오 응답을 확인했습니다.');
}
