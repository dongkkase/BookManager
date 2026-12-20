const history = [
    ['0.9.0', '12.17', '표지 격자와 도서 탐색', [
        ['표지 격자', '표지를 기준으로 책을 찾고 읽기 진행률을 확인합니다.'],
        ['조건 검색', '제목, 작가, 태그를 파일 형식과 함께 검색합니다.'],
        ['초성 탐색', '목록에서 찾을 제목의 첫 자음을 고릅니다.'],
    ]],
    ['0.8.2', '11.25', '선택 항목의 상세 정보', [
        ['도서 정보', '선택한 책의 작가, 출판사와 파일 위치를 확인합니다.'],
        ['이어서 읽기', '읽던 쪽과 남은 분량을 확인하고 책을 엽니다.'],
        ['파일 작업', '선택한 파일을 편집 도구로 보냅니다.'],
    ]],
    ['0.8.1', '11.03', '여러 파일 한 번에 선택', [
        ['다중 선택', '선택한 책의 수와 파일 용량을 합산합니다.'],
        ['작업 대상', '선택한 책을 검토한 뒤 이동할 폴더를 고릅니다.'],
    ]],
    ['0.8.0', '10.14', '나의 독서 기록', [
        ['이어서 읽기', '최근 펼친 책의 표지와 마지막 읽은 쪽을 확인합니다.'],
        ['독서 시간', '요일별 독서 시간을 한 주 단위로 비교합니다.'],
    ]],
    ['0.7.4', '09.20', '검색 결과와 빈 화면', [
        ['검색 결과 없음', '적용 중인 조건을 확인하고 검색어를 지웁니다.'],
        ['빈 폴더', '책이 없는 폴더에서 상위 폴더로 이동합니다.'],
    ]],
];

const addresses = [{ address: '192.0.2.10', name: '데모 Wi-Fi' }, { address: '192.0.2.79', name: '데모 Ethernet' }];
const exampleHistory = () => history.map(([version, date, name, topics]) => ({
    id: 'sample-' + version, name, tag: '시안 예시 · ' + version,
    publishedAt: '2026-' + date.replace('.', '-') + 'T02:00:00Z',
    body: '## ' + name + '\n\n' + topics.map(([title, text]) => '- **' + title + '** ' + text).join('\n'),
    assets: [],
}));

// All addresses are documentation examples. These records have no sockets, URLs, keys or device tickets.
export function demoServices(store, host, workshop, pairingImage, now = () => Date.now()) {
    const shared = {
        localIp: addresses[0].address, addresses, OPDS: { running: true, port: 8080, secure: true },
        Web: { running: true, port: 8082, secure: true }, WebDAV: { running: false },
    };
    const direct = {
        running: true, address: shared.localIp, port: 19421, interfaces: addresses,
        pairing: { qrDataUrl: pairingImage },
        devices: [
            { id: 'demo-phone', name: '가상 iPhone', lastSeenAt: '2026-12-16T08:23:35Z' },
            { id: 'demo-tablet', name: '가상 iPad', lastSeenAt: '2026-12-17T01:21:00Z' },
        ],
        libraries: store.config.libraries.map((path, i) => ({ id: 'demo-' + i, name: path.split('/').at(-1), path, shared: true })),
        jobs: [],
    };
    const checkAddress = address => {
        if (!addresses.some(item => item.address === address)) throw new Error('가상 네트워크를 선택해 주세요.');
    };
    const announce = (protocol, message) => {
        const log = '가상 서버 · ' + message;
        host.notify(log);
        store.events.emit('onServerLog', { message: log, protocol, status: structuredClone(shared), type: 'INFO' });
    };
    let serial = 0;
    let scan;
    const active = job => !['completed', 'cancelled', 'failed'].includes(job.status);
    const status = () => {
        for (const job of direct.jobs) {
            if (!active(job)) continue;
            const portion = Math.max(0, Math.min(1, (now() - job.createdAt - 1800) / 5000));
            job.status = portion >= 1 ? 'completed' : portion ? 'receiving' : 'queued';
            job.receivedEntryIds = job.entries.slice(0, Math.floor(job.entries.length * portion));
        }
        return structuredClone(direct);
    };
    function cancelJobs(match) {
        for (const job of direct.jobs) if (active(job) && match(job)) job.status = 'cancelled';
    }
    return {
        getReleases: exampleHistory,
        getServerStatus: () => structuredClone(shared),
        getServerAddresses: () => structuredClone(addresses),
        setServerAddress: address => {
            checkAddress(address);
            shared.localIp = store.config.sharing_server_address = address;
            return { address, status: structuredClone(shared) };
        },
        startServer: (type, { https, port, address }) => {
            if (!['OPDS', 'Web', 'WebDAV'].includes(type)) throw new Error('공유 형식을 선택해 주세요.');
            checkAddress(address);
            shared[type] = { running: true, port, secure: https };
            announce(type, '공유 중으로 표시했습니다. 실제 네트워크는 연결하지 않습니다.');
            return { running: true, port, localIp: address };
        },
        stopServer: type => {
            if (!['OPDS', 'Web', 'WebDAV'].includes(type)) throw new Error('공유 형식을 선택해 주세요.');
            shared[type] = { running: false };
            announce(type, '공유를 중지했습니다.');
            return { running: false };
        },
        getReadiveStatus: status,
        startReadiveServer: ({ address, port }) => {
            checkAddress(address);
            Object.assign(direct, { address, port, running: true });
            announce('Readive', '연동 중으로 표시했습니다. 예시 QR은 기기와 연결되지 않습니다.');
            return status();
        },
        stopReadiveServer: () => {
            cancelJobs(() => true);
            direct.running = false;
            announce('Readive', '연동을 중지했습니다.');
            return status();
        },
        revokeReadiveDevice: ({ deviceId }) => {
            cancelJobs(job => job.deviceId === deviceId);
            direct.devices = direct.devices.filter(device => device.id !== deviceId);
            announce('Readive', '가상 기기 등록을 해제했습니다.');
            return status();
        },
        scanReadiveTransfer: ({ paths }) => {
            scan = {
                id: 'scan-' + ++serial, entries: workshop.expand(paths).map((file, i) => ({
                    id: 'entry-' + i, kind: 'file', name: file.name, relativePath: file.name,
                    size: file.size, metadataBytes: 18000, coverBytes: 103250,
                })),
            };
            return scan;
        },
        requestReadiveDestinationPage: ({ parentId }) => ({
            name: parentId ? '읽을 책' : '내 서재', parentId, revision: 'demo-1', nextCursor: null,
            entries: parentId ? [] : ['읽을 책', '소설', '만화'].map((name, i) => ({
                id: 'device-folder-' + i, name, kind: 'directory', size: null,
            })),
        }),
        enqueueReadiveTransfer: ({ snapshotId, deviceId, destination, excludedIds = [] }) => {
            if (!direct.running || !direct.devices.some(device => device.id === deviceId)
                || !scan || scan.id !== snapshotId) throw new Error('가상 기기나 도서 목록이 바뀌었습니다.');
            const skipped = new Set(excludedIds);
            const files = scan.entries.filter(file => !skipped.has(file.id));
            if (!files.length) throw new Error('책을 선택해 주세요.');
            const title = files[0].name + (files.length > 1 ? ' 외 ' + (files.length - 1) + '권' : '');
            const job = {
                id: 'job-' + ++serial, deviceId, destination, title, origin: 'desktop-push',
                entries: files.map(file => file.id), receivedEntryIds: [], createdAt: now(), status: 'queued',
                summary: { files: files.length, bytes: files.reduce((sum, file) => sum + file.size, 0) },
            };
            direct.jobs = [job, ...direct.jobs.slice(0, 19)];
            scan = null;
            host.notify('가상 기기로 보내는 과정을 재현합니다. 실제 파일 전송은 없습니다.');
            return structuredClone(job);
        },
        cancelReadiveTransfer: request => {
            if (request.scan) scan = null;
            else cancelJobs(job => job.id === request.jobId);
            return { cancelled: true };
        },
    };
}
