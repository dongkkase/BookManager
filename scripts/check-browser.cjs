// Optional external browser smoke test for the HTTP client. The packaged
// desktop application never loads this code. Use only an isolated fixture.
const { app, BrowserWindow } = require('electron');
const { writeFileSync } = require('node:fs');
const { join, dirname, basename } = require('node:path');
const assert = require('node:assert/strict');
const { setTimeout: delay } = require('node:timers/promises');

const [base,folder] = process.argv.slice(-2);
assert.match(base,/^http:\/\/127\.0\.0\.1:\d+$/);
const tmp = dirname(dirname(folder));
assert.match(basename(tmp),/^bm-interop-/);
const output = process.env.BM_INTEROP_PICTURES;
app.setPath('userData',join(tmp,'browser-profile'));
app.commandLine.appendSwitch('disable-background-networking');
app.commandLine.appendSwitch('mute-audio');
app.disableHardwareAcceleration();
if (process.platform==='darwin') app.dock?.hide();

async function checkPage(book) {
    const window = new BrowserWindow({
        width:1100,height:820,show:false,webPreferences:{
            contextIsolation:true,nodeIntegration:false,sandbox:true,offscreen:true,backgroundThrottling:false,
            partition:'reader-fixture',
        },
    });
    const client = window.webContents;
    client.on('render-process-gone',(_event,details)=>console.error(details.reason,details.exitCode));
    client.setAudioMuted(true);
    client.setWindowOpenHandler(()=>({action:'deny'}));
    client.session.setPermissionRequestHandler((_wc,_key,answer)=>answer(false));
    client.session.webRequest.onBeforeRequest((info,answer)=>{
        const u = new URL(info.url);
        answer({cancel:!['blob:','data:','about:'].includes(u.protocol) && u.origin!==base});
    });
    const requests = [];
    const failures = [];
    client.session.webRequest.onCompleted(info=>{
        const url = new URL(info.url);
        if (url.origin!==base) return;
        const route = url.pathname.split('/').slice(0,4).join('/');
        if (info.statusCode < 400) requests.push(route);
        else if (!['/api/thumbnail','/favicon.ico'].includes(route)) failures.push(route);
    });
    client.on('did-fail-load',(_event,code,error,url)=>{
        console.error('Load failed',code,error,new URL(url).pathname);
    });
    client.on('console-message',(_event,level,message)=>{
        if (level>=3 && !message.includes('404')) console.error(message.slice(0,150));
    });
    const inspect = async expression => client.executeJavaScript(expression);
    const until = async (predicate,label) => {
        for(let i=0;i<100;i++) {
            if (await predicate()) return;
            await delay(120);
        }
        const state = await inspect('document.body.innerText.slice(0,220)');
        throw new Error(label + ' ' + JSON.stringify({requests:[...new Set(requests)].slice(-12),failures,state}));
    };
    const shot = async label => {
        await delay(550);
        if (!output) return;
        const page = await client.capturePage();
        assert.ok(!page.isEmpty());
        writeFileSync(join(output,'web-' + label + '.png'),page.toPNG());
    };
    try {
        if (book) {
            const [name,request]=book;
            await window.loadURL(base+'/viewer?viewer=1&webViewer=1&file='+encodeURIComponent(join(folder,name)));
            await until(()=>requests.includes('/api/viewer/'+request),name);
            await until(()=>inspect('document.body.innerText.length>1'),name+' content');
            await shot(name.split('.')[1]);
            assert.deepEqual(failures,[]);
            return;
        }
        await window.loadURL(base+'/');
        await until(()=>inspect("document.querySelectorAll('.library-card').length===1"),'library root');
        await inspect("document.querySelector('.library-card').click()");
        await until(()=>inspect("[...document.querySelectorAll('.library-card')].some(n=>n.textContent.includes('Browser'))"),'library folder');
        await inspect("[...document.querySelectorAll('.library-card')].find(n=>n.textContent.includes('Browser')).click()");
        await until(()=>inspect("document.querySelectorAll('.library-card').length===6"),'browser folder');
        await shot('library');
        assert.deepEqual(failures,[]);
    } finally {
        window.destroy();
    }
}

app.on('window-all-closed',()=>{});

async function run() {
    const cases = [['5.wav','audio-data'],['1.pdf','document'],['2.epub','epub-asset'],['3.cbz','comic-page'],['4.txt','text']];
    await checkPage(cases.find(([name])=>name===process.env.BM_TEST_READER));
}

app.whenReady().then(run).then(()=>app.exit(0)).catch(error=>{console.error(error);app.exit(1);});
