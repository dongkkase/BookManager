// Compare identical synthetic leaves in the archived Canvas renderer and Rust.
// This optional test never starts either library or loads the user's books.
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const { tmpdir } = require('node:os');
const { basename, dirname, join, resolve } = require('node:path');

const root = resolve(__dirname, '..');
const legacy = join(root, 'backup', 'legacy2');
const target = resolve(root, process.env.CARGO_TARGET_DIR || 'target', 'release', 'examples');
const binary = name => join(target, name + (process.platform === 'win32' ? '.exe' : ''));
const temp = fs.realpathSync(tmpdir());

// This function runs in an isolated renderer with local PNGs and no Node access.
async function inspect(group) {
    const { drawPageCurlFrame } = await import('./viewerPageCurlRenderer.js');
    const load = async name => {
        const img = new Image();
        img.src = './' + group + '/' + name + '.png';
        await img.decode();
        return img;
    };
    const pages = await Promise.all([0, 1, 2, 3].map(i => load('page-' + i)));
    const { width, height } = pages[0];
    const page = (index, x) => ({ image: pages[index], frame: { x, y: 0, width, height } });
    const sheet = document.createElement('canvas');
    sheet.height = height;
    const ctx = sheet.getContext('2d', { willReadFrequently: true });
    const results = [];
    // These are the turn parameters in examples/turn.rs.
    for (const [name, side, corner, touch] of [
        ['next', 'right', 'bottom', 0.86], ['prev', 'left', 'bottom', 0.86],
        ['top', 'right', 'top', 0.28], ['drag', 'left', 'top', 0.47],
        ['single', 'right', 'bottom', 0.86], ['single-prev', 'left', 'top', 0.28],
    ]) {
        const spread = !name.startsWith('single');
        sheet.width = width * (spread ? 2 : 1);
        const current = spread ? [page(0, 0), page(1, width)] : [page(0, 0)];
        const target = spread ? [page(2, 0), page(3, width)] : [page(1, 0)];
        for (const percent of [0, 4, 10, 16, 22, 28, 33, 40, 50, 60, 70, 80, 85, 90, 95, 98, 100]) {
            const img = await load('native/' + name + '-' + percent);
            if (img.width !== sheet.width || img.height !== height) throw new Error('책장 크기가 다릅니다.');
            ctx.clearRect(0, 0, sheet.width, height);
            drawPageCurlFrame(ctx, {
                width: sheet.width, height, current, target, side, corner, spread,
                touchY: touch * height, progress: percent / 100,
            });
            const reference = ctx.getImageData(0, 0, sheet.width, height).data;
            ctx.clearRect(0, 0, sheet.width, height);
            ctx.drawImage(img, 0, 0);
            const native = ctx.getImageData(0, 0, sheet.width, height).data;
            let error = 0, outliers = 0, shaded = 0, shadeError = 0;
            let referenceInk = 0, nativeInk = 0;
            for (let i = 0; i < native.length; i += 4) {
                if (reference[i + 3] !== 255 || native[i + 3] !== 255) {
                    throw new Error([group, name, percent, '투명한 픽셀'].join(' '));
                }
                const r = Math.abs(reference[i] - native[i]);
                const g = Math.abs(reference[i + 1] - native[i + 1]);
                const b = Math.abs(reference[i + 2] - native[i + 2]);
                error += r + g + b;
                if (Math.max(r, g, b) > 24) outliers++;
                if (group === 'paper' && (reference[i] < 251 || native[i] < 251)) {
                    shaded++;
                    shadeError += r + g + b;
                    referenceInk += 255 - reference[i];
                    nativeInk += 255 - native[i];
                }
            }
            results.push({
                name, percent, pixels: sheet.width * height, error, outliers,
                shaded, shadeError, referenceInk, nativeInk,
            });
        }
    }
    return results;
}

function check(group, frames) {
    assert.equal(frames.length, 102);
    const paper = group === 'paper';
    const sum = key => frames.reduce((total, row) => total + row[key], 0);
    const mean = sum('error') / (3 * sum('pixels'));
    const ratio = sum('outliers') / sum('pixels');
    console.log(group, frames.length, '장면, 채널별 평균 차이', mean.toFixed(3),
        '차이가 24를 넘은 픽셀', (100 * ratio).toFixed(3) + '%');
    // Allow rasterization and font differences across devices, but check each
    // frame too, so a missing transition cannot disappear into a low average.
    for (const row of frames) {
        const label = [group, row.name, row.percent + '%'].join(' ');
        if (row.percent === 0 || row.percent === 100) assert.equal(row.error, 0, label);
        const delta = row.error / (3 * row.pixels);
        assert.ok(delta < (paper ? 0.6 : 2), label + ' 평균 차이 ' + delta);
        assert.ok(row.outliers < row.pixels * 0.01, label + ' 픽셀 차이가 큰 영역이 1% 이상입니다.');
    }
    assert.ok(mean < (paper ? 0.2 : 0.5));
    if (paper) {
        // Compare only the union of the two shadows on unprinted paper.
        const shadeDelta = sum('shadeError') / (3 * sum('shaded'));
        const density = sum('nativeInk') / sum('referenceInk');
        console.log('그림자 평균 차이', shadeDelta.toFixed(3), '전체 농도 비율', density.toFixed(4));
        const landing = frames.filter(row => row.percent === 90 && !row.name.startsWith('single'));
        assert.equal(landing.length, 4);
        const region = key => landing.reduce((total, row) => total + row[key], 0);
        const seam = region('shadeError') / (3 * region('shaded'));
        console.log('두 쪽 보기 90% 지점의 그림자 평균 차이', seam.toFixed(3));
        assert.ok(shadeDelta < 1 && Math.abs(density - 1) < 0.03);
        assert.ok(seam < 6, '책장이 내려앉을 때 접힌 선 주변의 그림자를 확인하세요.');
    }
}

async function compare(work) {
    const { app, BrowserWindow, nativeImage } = require('electron');
    assert.equal(dirname(work), temp);
    assert.match(basename(work), /^bm-curl-[a-zA-Z0-9]{6}$/);
    assert.equal(fs.realpathSync(work), work);
    app.setPath('userData', join(work, 'profile'));
    app.dock?.hide();
    await app.whenReady();
    const paper = join(work, 'paper');
    fs.mkdirSync(paper);
    const width = 437, height = 611;
    const white = nativeImage.createFromBitmap(Buffer.alloc(width * height * 4, 255), { width, height }).toPNG();
    for (let i = 0; i < 4; i++) fs.writeFileSync(join(paper, 'page-' + i + '.png'), white);
    execFileSync(binary('turn'), [paper], { stdio: 'inherit' });

    const win = new BrowserWindow({
        show: false,
        webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
    });
    win.webContents.session.webRequest.onBeforeRequest((request, done) => {
        done({ cancel: !request.url.startsWith('file:') });
    });
    fs.writeFileSync(join(work, 'inspect.js'), 'window.comparePage = ' + inspect.toString() + ';');
    fs.writeFileSync(join(work, 'test.html'), '<!doctype html><meta charset="utf-8">' +
        '<meta http-equiv="Content-Security-Policy" content="default-src \'self\'">' +
        '<script type="module" src="./inspect.js"></script>');
    await win.loadFile(join(work, 'test.html'));
    for (const kind of ['pdf', 'epub', 'paper']) {
        check(kind, await win.webContents.executeJavaScript('window.comparePage("' + kind + '")'));
    }
    fs.writeFileSync(join(work, 'checked'), '306');
    win.destroy();
    app.quit();
}

function prepare() {
    const modulePath = join(legacy, 'node_modules', 'electron');
    assert.ok(fs.existsSync(modulePath), '기존 뷰어와 비교하려면 먼저 npm run legacy2:install을 실행하세요.');
    const electron = require(modulePath);
    const work = fs.mkdtempSync(join(temp, 'bm-curl-'));
    try {
        for (const name of ['viewerPageCurlRenderer.js', 'viewerPageCurlGeometry.js']) {
            fs.copyFileSync(join(legacy, 'src', name), join(work, name));
        }
        const env = { ...process.env, HOME: work, USERPROFILE: work, CFFIXED_USER_HOME: work };
        delete env.ELECTRON_RUN_AS_NODE;
        delete env.LEAF_SIZE;
        for (const [name, fixture] of [['pdf', '01 Coast.pdf'], ['epub', '02 바다를 걷는 시간.epub']]) {
            const dest = join(work, name);
            fs.mkdirSync(dest);
            execFileSync(binary('measure_pages'), [join(root, 'examples', 'books', fixture)], {
                env: { ...env, LEAF_FIXTURE_OUTPUT: dest, LEAF_PAGES: '4' }, stdio: 'inherit',
            });
            execFileSync(binary('turn'), [dest], { env, stdio: 'inherit' });
        }
        execFileSync(electron, [__filename, work, '--disable-background-networking', '--disable-component-update'],
            { env, stdio: 'inherit', timeout: 150000 });
        assert.equal(fs.readFileSync(join(work, 'checked'), 'utf8'), '306');
    } finally {
        fs.rmSync(work, { recursive: true, force: true, maxRetries: 3 });
    }
}

if (process.versions.electron) {
    compare(resolve(process.argv[2])).catch(error => {
        console.error(error);
        require('electron').app.exit(1);
    });
} else {
    prepare();
}
