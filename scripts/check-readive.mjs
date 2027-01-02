// A temporary legacy store, pinned self-signed certificate and loopback-only client.
import assert from 'node:assert/strict';
import { createHash, randomBytes, randomUUID, X509Certificate } from 'node:crypto';
import { basename, dirname, join } from 'node:path';
import { existsSync, writeFileSync, readFileSync, statSync } from 'node:fs';
import { Agent, request } from 'node:https';
import { connect } from 'node:tls';
import { setTimeout as delay } from 'node:timers/promises';
import { manualPairingCode } from '../backup/legacy2/electron/readive/manualPairing.js';
import { ReadiveStore } from '../backup/legacy2/electron/readive/store.js';
import { createSelfSignedCertificate } from '../backup/legacy2/electron/servers/sharingServers.js';

const hash = value => createHash('sha256').update(value).digest('hex');
const secret = () => randomBytes(32).toString('base64url');

function legacyCertificate(host) {
    // The legacy generator can leave a redundant leading zero in a random
    // serial number. Retry only that parsing error on a fresh test fixture.
    for (let attempt = 0; ; attempt++) {
        const pair = createSelfSignedCertificate({ localIp: host });
        try {
            return { ...pair, fingerprint: hash(new X509Certificate(pair.certPem).raw) };
        } catch (error) {
            if (attempt >= 2 || error.code !== 'ERR_OSSL_ASN1_INVALID_INTEGER') throw error;
        }
    }
}

export async function checkReadive({source,port,config,run,folder,library,root}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source) === 'catalog');
    const home = join(source,'readive-link');
    assert.ok(!existsSync(home));
    const host = '127.0.0.1';
    const previous = new ReadiveStore(home);
    const state = await previous.load();
    const { certPem, keyPem, fingerprint } = legacyCertificate(host);
    const privateFile = join(home,'private-key.pem');
    writeFileSync(privateFile,keyPem,{mode:0o600});
    writeFileSync(join(home,'certificate.pem'),certPem,{mode:0o600});
    const original = secret();
    const stamp = new Date().toISOString();
    state.devices.push({id:'device-old',name:'기존 태블릿',tokenHash:hash(original),pairedAt:stamp,lastSeenAt:stamp});
    state.extra = {preserve:true};
    const job = deviceId => ({deviceId,id:randomUUID(),state:'accepted',title:'예제 전송',createdAt:stamp,
        completedFileIds:[],manifest:{files:[],directories:[],totalBytes:0}});
    state.jobs.push(job('device-old'),job('device-new'));
    state.items.temporary = {deviceIds:['device-old','device-new']};
    await previous.save();
    writeFileSync(join(source,'config.json'),JSON.stringify({...config(),readive_address:host,readive_port:port}));
    const control = async op => (await run('service-direct-' + op)).direct;
    // The legacy leaf has CA=false. Require the exact fixture certificate before sending a single HTTP byte.
    const pinned = new Agent({keepAlive:false});
    pinned.createConnection = (_,ready) => {
        const peer = connect({host,port,rejectUnauthorized:false,timeout:4500});
        const fail = error => { peer.destroy(); ready(error); };
        peer.once('error',fail);
        peer.once('secureConnect',()=>{
            const der = peer.getPeerCertificate().raw;
            peer.off('error',fail);
            if (!der || hash(der)!==fingerprint) return fail(new Error('unexpected test certificate'));
            ready(null,peer);
        });
    };
    const txn = (expected,path,body,token,headers={}) => new Promise((resolve,reject)=>{
        const data = body === undefined ? undefined : Buffer.from(JSON.stringify(body));
        const req = request({host,port,agent:pinned,timeout:4500,method:data ? 'POST':'GET',
            path:'/readive/v1/' + path,headers:{Connection:'close',...(token ? {Authorization:'Bearer ' + token}:{}),
                ...(data ? {'Content-Type':'application/json','Content-Length':data.length}:{}),...headers}},res=>{
            const chunks = [];
            res.on('data',part=>chunks.push(part));
            res.on('error',reject);
            res.on('end',()=>{
                try {
                    const bytes = Buffer.concat(chunks);
                    assert.equal(res.statusCode,expected,path + ' ' + res.statusCode);
                    assert.equal(res.headers['cache-control'],'no-store');
                    if (res.headers['content-type']?.includes('application/json')) resolve(JSON.parse(bytes));
                    else resolve({bytes,headers:res.headers});
                } catch(e) {reject(e);}
            });
        });
        req.on('timeout',()=>req.destroy(new Error('loopback timeout')));
        req.on('error',reject);
        req.end(data);
    });
    const check = async test => {
        for (let i=0;i<6;i++) {
            await delay(350);
            const status = await control('inspect');
            if (test(status)) return status;
        }
        throw new Error('리디브 화면이 갱신되지 않았습니다.');
    };
    const before = await control('open');
    assert.ok(before.open && !before.error && !before.running && before.devices===1 && !before.qr && !before.prompt);
    const key = async name => (await run('service-key-' + name));
    assert.equal((await control('address')).picker, null);
    assert.equal((await key('up')).direct.picker, 1);
    assert.ok((await key('enter')).direct.manual);
    assert.equal((await key('tab')).focus, 5);
    assert.equal((await run('service-pointer-click-padding')).caretAtStart, true);
    assert.equal((await key('shift-tab')).control, 'readive-address');
    assert.equal((await key('down')).direct.picker, 0);
    assert.ok(!(await key('enter')).direct.manual);
    assert.equal((await key('tab')).focus, 6);
    assert.equal((await run('service-pointer-click-padding')).caretAtStart, true);
    await control('port-low');
    assert.equal((await key('down')).portEntry.value, 50);
    assert.equal((await key('shift-up')).portEntry.value, 1024);
    await control('port-high');
    assert.equal((await key('up')).portEntry.value, 65540);
    assert.equal((await key('down')).portEntry.value, 65535);
    await control('port-fraction');
    assert.equal((await key('up')).portEntry.value, 1235);
    await control('port-fraction');
    assert.equal((await key('down')).portEntry.value, 1234);
    const pressed = (await run('service-pointer-down-plus')).portEntry;
    assert.ok(pressed.held && !pressed.selected);
    await delay(800);
    const released = (await run('service-pointer-up-plus')).portEntry;
    assert.ok(!released.held && released.value > pressed.value);
    assert.equal((await run('service-direct-inspect')).portEntry.value, released.value);
    await control('port-restore');
    assert.equal((await key('shift-tab')).control, 'readive-address');
    assert.equal((await key('shift-tab')).control, 'toggle-readive');
    assert.equal((await key('shift-tab')).control, 'sharing-switch');
    const sharing = await key('enter');
    assert.ok(!sharing.direct.open && sharing.control === 'sharing-switch');
    const direct = await key('space');
    assert.ok(direct.direct.open && direct.control === 'sharing-switch');
    assert.equal((await key('tab')).control, 'toggle-readive');
    assert.ok(!(await control('manual')).running);
    assert.ok(!(await control('on')).running);
    await control('local');
    const started = await control('on');
    assert.ok(started.running && started.qr && !started.error);
    await control('help');
    const old = await txn(200,'jobs',undefined,original);
    assert.deepEqual(old.jobs.map(x=>x.id),[state.jobs[0].id]);
    await txn(403,'jobs',undefined,original,{Origin:'https://example.invalid'});
    await txn(400,'jobs?token=invalid',undefined,original);
    await txn(401,'jobs');
    const credentials = {deviceId:'device-new',nonce:randomBytes(32).toString('hex')};
    const requestBody = () => ({...credentials,requestId:randomUUID(),deviceName:'검사 휴대폰'});
    const a = requestBody();
    const manual = id => 'manual-pair/' + id;
    const begin = await txn(200,'manual-pair',a);
    assert.equal(begin.serverId,state.serverId);
    await txn(429,'manual-pair',requestBody());
    assert.equal((await txn(200,manual(a.requestId)+'/status',credentials)).status,'pending');
    const code = manualPairingCode(fingerprint,a.nonce,a.deviceId);
    assert.equal((await check(d=>d.prompt)).prompt,code);
    assert.equal((await key('tab')).modal, 'direct-deny');
    assert.equal((await key('shift-tab')).modal, 'direct-allow');
    assert.equal((await key('tab')).modal, 'direct-deny');
    await key('enter');
    assert.equal((await txn(200,manual(a.requestId)+'/status',credentials)).status,'denied');
    const b = requestBody();
    await txn(200,'manual-pair',b);
    await check(d=>d.prompt===code);
    if (process.platform === 'darwin') {
        await control('native-approval');
        await check(d => d.prompt === code && d.nativeApproval);
    }
    await txn(200,manual(b.requestId)+'/cancel',credentials);
    await check(d => !d.prompt && !d.nativeApproval);
    const c = requestBody();
    await txn(200,'manual-pair',c);
    await check(d=>d.prompt===code);
    await control('approve');
    const {ticket} = await txn(200,manual(c.requestId)+'/status',credentials);
    assert.equal(ticket.certificateSha256,fingerprint);
    assert.equal(ticket.serverId,state.serverId);
    assert.equal(ticket.host,host);
    assert.equal(ticket.port,port);
    const pair = {deviceName:c.deviceName,deviceId:c.deviceId,secret:ticket.secret};
    await txn(401,'pair',{...pair,deviceId:'device-wrong'});
    const { token } = await txn(200,'pair',pair);
    const cleared = await run('service-reset');
    assert.ok(cleared.direct.running && cleared.events===0);
    await txn(401,'pair',pair);
    await check(d=>d.devices===2);
    const refreshed = await run('service-direct-inspect');
    assert.equal(refreshed.events,0);
    assert.equal(refreshed.direct.devices,2);
    assert.deepEqual(refreshed.direct.jobDevices, state.jobs.map(job => job.deviceId));
    const { checkRemoteCatalog } = await import('./check-remote-catalog.mjs');
    await checkRemoteCatalog({source,folder,root,library,original,home,txn,config,token});
    const { checkMobileTransfer } = await import('./check-mobile-transfer.mjs');
    await checkMobileTransfer({source,folder,root,library,original,home,txn,token});
    const { checkDesktopTransfer } = await import('./check-desktop-transfer.mjs');
    await checkDesktopTransfer({source,folder,original,home,txn,token,control,check,press:key,run});
    const { checkReadingExchange } = await import('./check-reading-exchange.mjs');
    await checkReadingExchange({source,folder,original,home,txn,token,config,library});
    const { checkReadingActivity } = await import('./check-reading-activity.mjs');
    await checkReadingActivity({source,original,token,txn,library});
    await control('unpair-last');
    assert.ok((await key('enter')).direct.confirm);
    assert.ok((await key('escape')).direct.confirm);
    assert.equal((await key('tab')).control, 'unpair-cancel');
    assert.equal((await key('tab')).control, 'unpair-ok');
    assert.equal((await key('shift-tab')).control, 'unpair-cancel');
    assert.ok(!(await key('enter')).direct.confirm);
    assert.equal((await key('tab')).control, 'unpair');
    assert.deepEqual((await txn(200,'jobs',undefined,token)).jobs.map(j=>j.id),[state.jobs[1].id]);
    await control('revoke');
    const revoked = await control('confirm');
    assert.equal(revoked.devices, 1);
    assert.deepEqual(revoked.jobStates.slice(0, 2), ['accepted', 'cancelled']);
    await txn(401,'jobs',undefined,token);
    await txn(200,'jobs',undefined,original);
    const after = await control('off');
    assert.ok(!after.qr && !after.running);
    const persisted = await new ReadiveStore(home).load();
    assert.equal(persisted.serverId,state.serverId);
    assert.equal(persisted.devices.length,1);
    assert.equal(persisted.jobs[1].state,'cancelled');
    assert.equal(persisted.jobs[0].state,'accepted');
    assert.deepEqual(persisted.items.temporary.deviceIds,['device-old']);
    assert.deepEqual(persisted.extra,state.extra);
    await control('history');
    assert.equal((await key('tab')).control, 'cancel-delivery');
    const stopped = (await key('enter')).direct;
    assert.ok(!stopped.running && !stopped.qr);
    assert.equal(stopped.jobStates[0], 'cancelled');
    assert.equal((await key('shift-tab')).control, 'send-history');
    const cancelled = await new ReadiveStore(home).load();
    assert.deepEqual(cancelled.jobs[0], { ...persisted.jobs[0], state: 'cancelled' });
    assert.deepEqual(cancelled.jobs.slice(1), persisted.jobs.slice(1));
    for (const s of [original,token,ticket.secret]) assert.ok(!JSON.stringify(persisted).includes(s));
    assert.equal(statSync(privateFile).mode & 0o777,0o600);
    assert.ok(readFileSync(privateFile,'utf8')===keyPem);
    assert.equal(config().readive_port,port);
    console.log('리디브 · 기존 인증서와 등록 정보, 코드 대조·거절·취소·승인·재사용 차단, 기기별 해제와 저장을 확인했습니다.');
}
