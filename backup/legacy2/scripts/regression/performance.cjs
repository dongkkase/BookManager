const { app, BrowserWindow, session } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const { fileURLToPath } = require('node:url');

const root = process.env.BOOKMANAGER_CHECK;
if (!root || __dirname !== path.join(root, 'app')) throw new Error('Use the isolated test:desktop launcher');
const out = path.join(root, 'results');
const dist = path.join(__dirname, 'dist');
const legacy = process.argv.includes('--check-legacy');
const quick = process.argv.includes('--quick');
const source = fs.readFileSync(path.join(__dirname, 'electron', 'preload.cjs'), 'utf8');
const names = [...new Set([...source.matchAll(/^ {2,4}(\w+):\s/gm)].map(match => match[1]))];
const report = { legacy, quick, platform: process.platform, electron: process.versions.electron, samples: [], passed: false };
const write = () => fs.writeFileSync(path.join(out, 'summary.json'), JSON.stringify(report, null, 2));

app.commandLine.appendSwitch('enable-precise-memory-info');

// The sandboxed renderer receives generated records only. There is no application IPC.
function fixture(methods) {
    const { contextBridge } = require('electron');
    const count = Number(process.argv.find(value => value.startsWith('--size=')).slice(7));
    const libraries = ['/probe/books', '/probe/other'];
    const config = {
        libraries, dup_check_folders: libraries, folder_last_source: 'folder', folder_last_path: libraries[0],
        language: 'ko', lang: 'ko', app_color_mode: 'light', motion_preference: 'reduced',
        folder_view_mode: 'thumbnail', folder_detail_visible: false, last_tab_id: 'folder',
    };
    const covers = Array.from({ length: 24 }, (_, i) => 'data:image/svg+xml,' + encodeURIComponent(
        '<svg xmlns="http://www.w3.org/2000/svg" width="92" height="138"><rect width="100%" height="100%" fill="hsl('
        + i * 15 + ',45%,42%)"/><text fill="white" x="20" y="65">' + (i + 1) + '</text></svg>',
    ));
    const counters = {};
    const subscriptions = {};
    const file = (dir, i) => {
        const series = '서재 ' + String(i % 36).padStart(2, '0');
        const title = '도서 ' + String(i + 1).padStart(6, '0');
        const name = title + '.cbz';
        const full = dir + '/' + name;
        return {
            path: full, full_path: full, folder_path: dir, name, title, series, author: '저자 ' + (i % 78),
            book_type: 'comic', ext: '.cbz', size: 32000000 + i, page_count: 132, mtime: 1790000000 - i,
            has_metadata: true, cover: covers[i % 24], isDirectory: false,
        };
    };
    const length = dir => dir === libraries[0] ? count : 1;
    const response = {
        getConfig: () => config,
        saveConfig: patch => Object.assign(config, patch),
        getAppVersion: () => '3.20.0',
        getReleases: () => [],
        getRoots: () => ['/probe'],
        getSpecialPaths: () => ({ home: '/probe' }),
        getAudioMiniPlayerState: () => null,
        getServerStatus: () => ({}),
        listBundledFonts: () => [],
        getReadingStates: () => [],
        checkMissingVolumes: () => ({ missing: [] }),
        stat: value => ({ path: value, exists: true, isDirectory: !value.endsWith('.cbz') }),
        getLibraryScanStates: () => libraries.map((libraryPath, i) => ({
            status: 'indexed', libraryPath, indexedCount: i ? 1 : count, needsScan: false,
        })),
        getLibraryFolderChildren: () => ({ indexed: true, children: [] }),
        readDir: dir => {
            if (dir === '/probe') return libraries.map(value => ({ name: value.split('/').pop(), path: value, isDirectory: true }));
            if (!libraries.includes(dir)) return [];
            return Array.from({ length: length(dir) }, (_, i) => ({
                name: '도서 ' + String(i + 1).padStart(6, '0') + '.cbz', isFile: true, isDirectory: false,
            }));
        },
        scanFolder: async dir => {
            // Let the renderer commit its quick-list result before the next mock IPC reply.
            await new Promise(resolve => setTimeout(resolve, 45));
            const rows = Array.from({ length: length(dir) }, (_, i) => file(dir, i));
            counters.scanReplies = (counters.scanReplies || 0) + 1;
            return rows;
        },
        getFolderDetails: () => ({ success: true, details: { fileCount: count, folderCount: 0 } }),
        getFilePreview: filePath => file(filePath.includes('/other/') ? libraries[1] : libraries[0],
            Math.max(0, Number(filePath.match(/(\d+)\.cbz$/)?.[1] || 1) - 1)),
        listRecentReading: () => [],
        readingLists: () => ({ files: [], collections: [], success: true }),
        showMessage: () => 'no',
    };
    const api = { platform: process.platform };
    for (const name of new Set([...methods, ...Object.keys(response)])) {
        if (name === 'platform') continue;
        if (/^on[A-Z]/.test(name)) {
            api[name] = () => {
                subscriptions[name] = (subscriptions[name] || 0) + 1;
                return () => { subscriptions[name]--; };
            };
        } else {
            api[name] = async (...args) => {
                counters[name] = (counters[name] || 0) + 1;
                return response[name] ? response[name](...args) : /^(get|list|read|search|load)/.test(name) ? [] : { success: true };
            };
        }
    }
    contextBridge.exposeInMainWorld('electronAPI', api);
    contextBridge.exposeInMainWorld('probeStats', () => ({ counters: { ...counters }, subscriptions: { ...subscriptions } }));
}

async function measure(probe, count, cycle) {
    const sandbox = session.fromPartition('probe-' + count + '-' + cycle);
    sandbox.webRequest.onBeforeRequest((details, done) => {
        const url = new URL(details.url);
        const local = url.protocol === 'file:' && path.resolve(fileURLToPath(url)).startsWith(dist + path.sep);
        done({ cancel: !(local || ['data:', 'blob:'].includes(url.protocol)) });
    });
    const win = new BrowserWindow({
        width: 1440, height: 960, useContentSize: true, show: false,
        webPreferences: {
            partition: 'probe-' + count + '-' + cycle,
            preload: path.join(__dirname, 'synthetic.cjs'),
            sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false,
            additionalArguments: ['--size=' + count],
        },
    });
    const contents = win.webContents;
    const errors = [];
    contents.on('console-message', (_, level, message) => {
        if (level === 3) errors.push(String(message).slice(0, 220));
    });
    try {
        await win.loadFile(path.join(dist, 'index.html'));
        const result = await contents.executeJavaScript('(' + probe.toString() + ')(' + JSON.stringify({
            count, cycle, legacy, repetitions: cycle === 0 && count === 128640 ? (quick ? 1 : 20) : 0,
        }) + ')');
        const metrics = app.getAppMetrics().find(item => item.pid === contents.getOSProcessId());
        if (errors.length) throw new Error(errors.join('\n').slice(0, 500));
        return { count, cycle, ...result, rendererKiB: metrics?.memory.workingSetSize };
    } catch (error) {
        const note = await contents.executeJavaScript('JSON.stringify([document.body.innerText.slice(0, 520), window.probeStats?.().counters])').catch(() => '');
        throw new Error(JSON.stringify({ count, cycle, message: error.message, note, errors: errors.slice(0, 4) }));
    } finally {
        win.destroy();
    }
}

app.on('window-all-closed', () => {});
app.whenReady().then(async () => {
    fs.writeFileSync(path.join(__dirname, 'synthetic.cjs'), '(' + fixture.toString() + ')(' + JSON.stringify(names) + ');');
    const { libraryProbe } = await import('./libraryProbe.js');
    for (const count of quick ? [0, 50, 128640] : [0, 1, 50, 3000, 3001, 128640]) {
        for (let cycle = 0; cycle < (quick ? 1 : 5); cycle++) {
            report.samples.push(await measure(libraryProbe, count, cycle));
            write();
        }
    }
    const large = report.samples.filter(sample => sample.count === 128640);
    report.readyMs = Math.round(large.reduce((sum, row) => sum + row.cold.ms, 0) / large.length);
    report.rendererKiB = Math.max(...large.map(row => row.rendererKiB));
    const lastPath = '/probe/books/도서 128640.cbz';
    for (const sample of large) {
        for (const cycle of sample.cycles) {
            if (cycle.ends.some(view => view.mounted > 140 || view.last !== lastPath)) {
                throw new Error('Viewport was not bounded or did not show the last item');
            }
            if (!legacy && (cycle.lower.movement <= 0 || cycle.upper.movement >= 0 ||
                !cycle.lower.highlighted || !cycle.upper.highlighted)) throw new Error('Edge selection did not move');
            if (cycle.final.subscriptions !== sample.warm.subscriptions || cycle.final.loads !== sample.warm.loads) {
                throw new Error('Unexpected subscriptions or directory reload');
            }
        }
    }
    report.passed = true;
    write();
    app.exit(0);
}).catch(error => {
    console.error(error);
    write();
    app.exit(1);
});
