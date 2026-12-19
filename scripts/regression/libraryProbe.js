// Serialized into a private Electron renderer by performance.cjs. No app state is read.
export async function libraryProbe({ count, legacy, repetitions }) {
    const first = selector => document.querySelector(selector);
    const items = () => document.querySelectorAll('.view-container [data-file-path]');
    const scroller = () => first('.view-container .thumbnail-grid, .view-container .tile-grid, .view-container .file-table-container');
    const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
    const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
    const now = () => Math.round(performance.now());
    const longTasks = [];
    let imagesReady = 0;
    document.addEventListener('load', event => {
        if (event.target instanceof HTMLImageElement) imagesReady++;
    }, true);
    const observer = new PerformanceObserver(batch => {
        for (const { startTime, duration } of batch.getEntries()) {
            longTasks.push([Math.round(startTime), Math.round(duration)]);
        }
    });
    observer.observe({ type: 'longtask', buffered: true });
    const waitUntil = async (fn, label, max = 30000) => {
        const start = now();
        while (!fn()) {
            if (now() - start > max) throw new Error(`Timeout: ${label}, ${items()[0]?.dataset.filePath}, ${scroller()?.className}`);
            await frame();
        }
        await frame();
        await frame();
    };
    const stats = (ms = 0) => {
        const { counters, subscriptions } = window.probeStats();
        const nodes = items();
        return {
            ms, mounted: nodes.length, dom: document.getElementsByTagName('*').length,
            heapBytes: performance.memory.usedJSHeapSize, images: document.images.length, imagesReady,
            previewCalls: counters.getFilePreview || 0, loads: counters.scanFolder || 0,
            subscriptions: Object.values(subscriptions).reduce((sum, n) => sum + n, 0),
            last: nodes[nodes.length - 1]?.dataset.filePath,
        };
    };
    const ready = (dir, n) => {
        if (!scroller() && !first('.view-container')) return false;
        if (!n) return !items().length && window.probeStats().counters.scanFolder;
        return items()[0]?.dataset.filePath.startsWith('/probe/' + dir + '/');
    };
    await waitUntil(() => ready('books', count), 'cold');
    const cold = stats(now());
    await waitUntil(() => window.probeStats().counters.scanReplies >= (count ? 2 : 1), 'metadata');
    const metadata = stats(now());
    await delay(150);
    const navigate = async (dir, n) => {
        const button = first(`[data-folder-sidebar-path="/probe/${dir}"] .library-list-main`);
        if (!button) throw new Error('Missing library ' + dir);
        const start = now();
        button.click();
        await waitUntil(() => ready(dir, n), 'revisit ' + dir);
        return stats(now() - start);
    };
    await navigate('other', 1);
    await delay(150);
    const warm = await navigate('books', count);
    await delay(200);
    const cycles = [];
    const key = (value, code, metaKey = false) => {
        for (const type of ['keydown', 'keyup']) {
            document.body.dispatchEvent(new KeyboardEvent(type, { key: value, code, metaKey, bubbles: true, cancelable: true }));
        }
    };
    const select = () => first('.view-container [data-file-path].selected');
    const clear = async () => {
        key('Escape', 'Escape');
        await waitUntil(() => !select(), 'cancel', 4000);
    };
    const stroke = async (down) => {
        const el = scroller();
        const rect = el.getBoundingClientRect();
        const mouse = (type, x, y) => el.dispatchEvent(new MouseEvent(type, {
            clientX: x, clientY: y, button: 0, buttons: type === 'mouseup' ? 0 : 1,
            bubbles: true, cancelable: true,
        }));
        const edge = down ? rect.bottom - 2 : rect.top + 2;
        const start = el.scrollTop;
        mouse('mousedown', rect.left + 4, edge + (down ? -250 : 250));
        mouse('mousemove', rect.left + rect.width * 0.6, edge);
        await delay(165);
        mouse('mouseup', rect.left + rect.width * 0.6, edge);
        await frame();
        await frame();
        const row = { movement: Math.round(el.scrollTop - start), highlighted: Boolean(select()) };
        await clear();
        return row;
    };
    const groupBy = async (item) => {
        first('.folder-toolbar > .toolbar-dropdown:first-child button').click();
        await waitUntil(() => first('.folder-toolbar-menu .dropdown-item'), 'group menu');
        first(`.folder-toolbar-menu .dropdown-item:nth-child(${item})`).click();
        await waitUntil(() => !first('.folder-toolbar-menu .dropdown-item'), 'group selected');
    };
    const exerciseStart = now();
    for (let iteration = 0; iteration < repetitions; iteration++) {
        const timings = {};
        const run = async (key, action) => {
            const start = now();
            await action();
            timings[key] = now() - start;
        };
        const ends = [];
        for (const [i, name] of [[1, 'file-table-container'], [3, 'tile-grid'], [2, 'thumbnail-grid']]) {
            await run(name, async () => {
                first(`.view-controls > button:nth-of-type(${i})`).click();
                await waitUntil(() => scroller()?.classList.contains(name) && items().length, name);
                await waitUntil(() => scroller().style.scrollBehavior !== 'auto', 'settled ' + name);
            });
            const view = scroller();
            const edge = async (bottom) => {
                const old = items()[0].dataset.filePath;
                view.scrollTop = bottom ? view.scrollHeight : 0;
                await waitUntil(() => items().length && items()[0]?.dataset.filePath !== old, 'scroll ' + name + ' ' + bottom + ' ' + view.scrollHeight + '/' + view.scrollTop, 3000);
            };
            await run(name + '-end', () => edge(true));
            const end = stats();
            ends.push(end);
            await run(name + '-start', () => edge(false));
        }
        const lower = await stroke(true);
        const upper = await stroke(false);
        await run('selectAll', async () => {
            key('a', 'KeyA', true);
            await waitUntil(select, 'select all', 5000);
        });
        await run('clearAll', clear);
        if (!legacy) {
            await run('group', async () => {
                await groupBy(4);
                await waitUntil(() => first('.browse-group-toggle'), 'series');
            });
            const toggle = () => first('.browse-group-toggle');
            await run('collapse', async () => {
                toggle().click();
                await waitUntil(() => toggle()?.getAttribute('aria-expanded') === 'false', 'collapse');
            });
            await run('expand', async () => {
                toggle().click();
                await waitUntil(() => toggle()?.getAttribute('aria-expanded') === 'true', 'expand');
            });
            await run('ungroup', () => groupBy(1));
        }
        cycles.push({ timings, ends, lower, upper, final: stats() });
    }
    await delay(100);
    const final = stats();
    observer.disconnect();
    return { cold, metadata, warm, exerciseStart, cycles, final, longTasks, ...window.probeStats() };
}
