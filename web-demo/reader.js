import { CLIP_DURATION, comicPages, epubBook, pdfBook, silentTrack, textBook } from './bookContent.js';

const format = { EPUB: 'epub', TXT: 'text', CBZ: 'comic', PDF: 'pdf', M4B: 'audio' };
const clamp = n => Math.min(1, Math.max(0, Number(n) || 0));

export function progressFor(file, state, now) {
    const audio = file.book_type === 'audio';
    const count = Math.max(1, Number(state.pageCount) || file.page_count);
    const index = Math.max(0, Math.min(count - 1, Math.floor(Number(state.pageIndex) || 0)));
    const percent = 100 * clamp(audio
        ? state.positionSeconds / (state.durationSeconds || CLIP_DURATION)
        : state.locator?.normalizedPosition ?? ((index + 1) / count));
    const time = new Date(now).toISOString();
    return {
        filePath: file.path, format: state.format || format[file.format], lastReadAt: time, updatedAt: time,
        pageIndex: index, pageCount: count, scrollPercent: percent,
        status: percent >= 100 ? 'completed' : 'reading',
        durationSeconds: audio ? file.duration_seconds : 0,
        positionSeconds: audio ? file.duration_seconds * percent / 100 : 0,
    };
}

// The library owns the in-memory changes. Viewer frames only see the session they opened.
export function createReader(store, host, clock, drafts = new Map()) {
    const { storage, config } = store;
    return function openReader(path) {
        if (drafts.has(path)) {
            const id = 'draft';
            const content = drafts.get(path);
            const first = { id, filePath: path, fileName: path.split('/').at(-1), type: 'epub', preview: true };
            host.showReader({
                storage, clock, reading: {
                    first, config: { ...config, readingLibraryPaths: config.libraries },
                    book: () => ({ format: 'EPUB', content }), save() {},
                },
                finish() {},
            });
            return { success: true };
        }
        const initial = store.find(path);
        if (!initial || !format[initial.format]) return { success: false, message: '이 예시 도서를 열 수 없습니다.' };
        const siblings = store.getBooks(initial.folder_path).filter(book =>
            format[book.format] && (book.book_type === 'audio') === (initial.book_type === 'audio'));
        const touched = new Set();
        const sessions = new Map();
        function session(file) {
            if (!file) return null;
            const index = siblings.findIndex(book => book.id === file.id);
            const type = format[file.format];
            const key = 'bookmanager-viewer-prefs:' + type;
            if (!storage.getItem(key)) {
                storage.setItem(key, JSON.stringify({
                    flowMode: type === 'pdf' ? 'single' : 'spread',
                    toolbarPinnedOpen: true, slideNavOpen: false, spreadCoverFirst: false,
                    readerSettings: { theme: config.app_color_mode === 'dark' ? 'dark' : 'white', epubStyle: 'optimized' },
                }));
            }
            const id = String(file.id);
            sessions.set(id, file.id);
            touched.delete(file.path);
            touched.add(file.path);
            return {
                id, type, filePath: file.path, fileName: file.name,
                adjacent: { hasPrevious: index > 0, hasNext: index >= 0 && index + 1 < siblings.length },
            };
        }
        const book = id => {
            const file = store.byId(sessions.get(id));
            if (!file) throw new Error('데모 독서 세션이 종료되었습니다.');
            return file;
        };
        const first = session(initial);
        host.showReader({
            storage, clock,
            reading: {
                first, book,
                cover: id => store.art.cover(book(id)),
                config: { ...config, readingLibraryPaths: config.libraries },
                adjacent: (id, direction) => {
                    const index = siblings.findIndex(item => item.id === book(id).id);
                    return { session: session(siblings[index + (Number(direction) < 0 ? -1 : 1)]) };
                },
                audioQueue: id => ({
                    currentIndex: siblings.findIndex(item => item.id === book(id).id),
                    items: siblings.map(row => ({
                        title: row.title, fileName: row.name, current: row.id === book(id).id,
                    })),
                }),
                switchTrack: name => ({ session: session(siblings.find(item => item.name === name)) }),
                save(id, state) {
                    if (!sessions.has(id)) return;
                    const file = book(id);
                    store.update(file.path, { readingState: progressFor(file, state, clock()) });
                },
            },
            finish() {
                sessions.clear();
                const ordered = new Set([...[...touched].reverse(), ...store.recent]);
                store.recent.clear();
                for (const item of ordered) store.recent.add(item);
                store.changed();
                store.recentChanged();
            },
        });
        return { success: true };
    };
}

export function viewerApi(host) {
    const { reading, notify, closeReader } = host;
    const { book, first } = reading;
    const comic = new URL('./samples/comic.png', document.baseURI).href;
    const unsupported = async () => {
        notify('웹 데모에서 외부 조회와 음성 합성은 실행하지 않습니다.');
        return { success: false, canceled: true };
    };
    const unsubscribe = () => () => {};
    let pdf;
    let clip;
    return Object.freeze({
        getCurrentSession: async () => first,
        onLoadSession: unsubscribe,
        onConfigChange: unsubscribe,
        getConfig: async () => structuredClone(reading.config),
        getFullscreenState: async () => ({ fullscreen: false }),
        toggleFullscreen: async () => host.expand(),
        openAdjacent: async (id, direction) => reading.adjacent(id, direction),
        openAudioQueueItem: async (_, name) => reading.switchTrack(name),
        listBundledFonts: async () => [],
        listSystemFonts: async () => [],
        getSupertonicModelStatus: async () => ({ installed: false }),
        openTtsSettings: unsupported,
        openExternal: unsupported,
        listComicPages: async id => ({ pages: comicPages(book(id), comic) }),
        getComicPage: async () => ({ dataUrl: comic }),
        getDocumentData: async id => {
            const data = await pdfBook(book(id).page_count);
            if (pdf) URL.revokeObjectURL(pdf);
            pdf = URL.createObjectURL(data);
            return { documentUrl: pdf };
        },
        getText: async id => ({ text: book(id).text ?? textBook(book(id)) }),
        getEpubText: async id => book(id).content || epubBook(book(id)),
        getAudioData: async id => {
            const file = book(id);
            clip ??= URL.createObjectURL(silentTrack());
            notify('재생과 탐색을 확인할 수 있는 2분 분량의 무음 예시입니다.');
            return {
                documentUrl: clip, mime: 'audio/wav',
                metadata: {
                    title: file.title, artist: file.author, album: '무음 재생 예시',
                    artworkDataUrl: reading.cover(id), durationSeconds: CLIP_DURATION,
                },
            };
        },
        listAudioQueue: async id => reading.audioQueue(id),
        getReadiveReadingState: async id => {
            const file = book(id);
            const state = file.readingState;
            if (!state) return null;
            if (file.book_type === 'audio') {
                return { ...state, durationSeconds: CLIP_DURATION, positionSeconds: state.scrollPercent * CLIP_DURATION / 100 };
            }
            if (file.format === 'TXT' || (file.format === 'EPUB' && !localStorage.getItem('bookmanager-viewer-state:' + file.path))) {
                return { ...state, locator: { kind: 'normalized', normalizedPosition: state.scrollPercent / 100 } };
            }
            return state;
        },
        saveReadingState: async (id, state) => reading.save(id, state),
        recordReadingActivity: async () => {},
        closeWindow: async () => closeReader(),
    });
}
