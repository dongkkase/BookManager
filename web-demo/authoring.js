import { createChapter, createProject, newId, paragraph, textContent, validateProject } from '../electron/epubEditor/model.js';
import { applyProjectChanges } from '../electron/epubEditor/projectChanges.js';

const scenes = [
    ['빛이 닿는 곳', '밤이 되면 바다 위로 별들이 모였다. 어떤 별은 작은 물결에도 흩어졌고, 어떤 별은 닻을 내린 듯 새벽까지 제자리를 지켰다.'],
    ['파도의 나침반', '선실의 낡은 나침반은 언제부터인가 북쪽을 가리키지 않았다. 우리는 두 겹으로 포개지는 파도 소리를 따라 천천히 돛을 돌렸다.'],
    ['두 번째 위성', '수첩의 마지막 장에는 지워진 원이 하나 있었다. 그 위로 빛을 비추자 희미하게 남은 연필 자국이 또 하나의 궤도를 그렸다.'],
    ['수평선 너머', '한낮의 바다에는 경계가 없었다. 섬의 그림자가 처음 보였을 때 우리는 누구도 먼저 손을 뻗지 않았다.'],
    ['귀항', '낮게 울리는 고동 소리 사이로 작은 항구가 다가왔다. 먼 곳을 오래 떠돈 불빛이 마침내 집 앞에 닿았다.'],
];
const closing = '배가 떠나고 나서야 우리는 알았다. 별빛도 물결을 따라 흘러간다는 것을.';

const imageAsset = (id, name, size) => ({ id, name, mime: 'image/png', kind: 'image', extension: 'png', size });

export function sampleProject(coverSize, seaSize) {
    const book = createProject();
    Object.assign(book.metadata, { title: '별의 항해자', author: '윤서린', publisher: '은하문고' });
    book.cover = { ...book.cover, mode: 'image', assetId: 'a_cover' };
    book.assets = [imageAsset('a_cover', '표지.png', coverSize), imageAsset('a_sea', '바다.png', seaSize)];
    book.chapters = scenes.map(([title, line], index) => {
        const chapter = createChapter(title);
        chapter.content.content = [
            { type: 'heading', attrs: { id: 'h_' + index, level: 2 }, content: [{ type: 'text', text: title }] },
            paragraph(line),
            { type: 'image', attrs: { assetId: 'a_sea', width: 86, align: 'center', alt: '푸른 바다' } },
        ];
        if (!index) chapter.content.content.push(paragraph(closing));
        return chapter;
    });
    validateProject(book);
    return book;
}

function readingCopy(project, images) {
    const chapters = project.chapters.map(chapter => ({
        title: chapter.title, name: chapter.id + '.xhtml', text: textContent(chapter.content),
        blocks: chapter.content.content.map(block => {
            if (block.type === 'image') {
                return { type: 'image', hasImage: true, src: images.get(block.attrs.assetId)?.url, alt: block.attrs.alt || '' };
            }
            return { type: 'paragraph', text: textContent(block) };
        }),
    }));
    const toc = project.chapters.flatMap((chapter, index) => chapter.inToc
        ? [{ title: chapter.tocTitle || chapter.title, href: chapters[index].name, chapterIndex: index, depth: 0 }] : []);
    return { chapters, toc, metadata: project.metadata, fonts: [] };
}

function changeLibrary(library, type, key, request) {
    const field = key + 's';
    const list = library[field];
    const response = () => ({ revision: library.revision, [field]: structuredClone(list) });
    if (request.action === type + 'List') return response();
    if (request.revision !== library.revision) throw new Error('다른 편집이 진행되었습니다.');
    const id = request[key + 'Id'] || request[key]?.id || newId(key);
    const index = list.findIndex(item => item.id === id);
    if (request.action === type + 'Import') return structuredClone(list[index]);
    if (request.action === type + 'Delete') {
        if (index === -1) throw new Error('항목이 없습니다.');
        list.splice(index, 1);
    } else if (request.action === type + 'Save') {
        const item = { ...structuredClone(request[key]), id };
        if (key === 'template') item.assets = library.assets.filter(asset => JSON.stringify(item.content).includes(asset.id));
        if (index === -1) list.push(item);
        else list[index] = item;
    } else throw new Error('지원되지 않는 저장 작업입니다.');
    library.revision++;
    return { ...response(), selectedId: id };
}

export function createAuthoring(store, host, preview, loadImage = async url => {
    const response = await fetch(url);
    if (!response.ok) throw new Error('예시 이미지를 열지 못했습니다.');
    return new Uint8Array(await response.arrayBuffer());
}) {
    const projects = new Map();
    const images = new Map();
    const libraries = {
        cssPreset: { key: 'preset', revision: 0, presets: [] },
        template: { key: 'template', revision: 0, templates: [] },
        paragraphFormat: { key: 'format', revision: 0, formats: [] },
    };
    let prepared;
    let lastSaved;
    let imageNumber = 0;
    function remember(project, savedRevision = -1) {
        const entry = { sessionId: project.id, project, savedRevision, updatedAt: new Date().toISOString() };
        projects.set(project.id, entry);
        return entry;
    }
    const list = () => [...projects.values()].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)).map(({ updatedAt, project }) => ({
        id: project.id, title: project.metadata.title, author: project.metadata.author,
        chapterCount: project.chapters.length, updatedAt,
    }));
    async function prepare() {
        const url = new URL('../src/images/dashboard-sea.png', import.meta.url).href;
        const data = await loadImage(url);
        images.set('a_sea', { url, data });
        images.set('a_cover', { url: store.art.samples[0] });
        const sample = sampleProject(store.art.sizes[0], data.length);
        remember(sample, 0);
        return sample;
    }
    const unsupported = () => {
        host.notify('데모에서는 예시 원고와 이미지로 편집할 수 있습니다. 외부 파일은 가져오지 않습니다.');
        return { canceled: true };
    };
    async function act(request) {
        const { action, id, sessionId, assetId, language } = request;
        const sample = await (prepared ??= prepare());
        if (action === 'list') return { projects: list() };
        if (action === 'restore') return structuredClone(projects.get(id));
        if (action === 'create') return structuredClone(remember(createProject(request.template, language)));
        if (action === 'recoveryDelete') {
            projects.delete(id);
            return { projects: list() };
        }
        if (['open', 'importEpub', 'recoveryDuplicate'].includes(action)) {
            const prior = action === 'recoveryDuplicate' ? projects.get(id).project : action === 'open' && lastSaved ? lastSaved : sample;
            const copy = structuredClone(prior);
            copy.id = newId('p');
            if (action === 'recoveryDuplicate') copy.metadata.title += ' 사본';
            const entry = remember(copy, action === 'open' ? copy.revision : -1);
            return action === 'recoveryDuplicate' ? { projects: list(), duplicatedId: copy.id } : structuredClone(entry);
        }
        if (action === 'asset' || action === 'templateAsset') {
            const image = images.get(assetId);
            if (!image) throw new Error('이미지를 찾을 수 없습니다.');
            image.data ??= await loadImage(image.url);
            return { data: image.data.slice(), mime: image.mime || 'image/png' };
        }
        const current = projects.get(sessionId);
        for (const [type, library] of Object.entries(libraries)) {
            if (!action.startsWith(type)) continue;
            if (type === 'template' && action === 'templateSave') library.assets = current.project.assets;
            return changeLibrary(library, type, library.key, request);
        }
        if (['recover', 'save', 'export', 'previewViewer'].includes(action)) {
            const project = request.changes ? applyProjectChanges(current.project, structuredClone(request.changes))
                : structuredClone(request.project);
            validateProject(project);
            if (project.id !== current.sessionId || project.revision < current.project.revision) {
                return { ok: false, error: { code: 'RECOVERY_CONFLICT' } };
            }
            const { revision } = project;
            remember(project, action === 'save' ? revision : current.savedRevision);
            if (action === 'recover') return { revision };
            const filePath = '/가상 원고/' + project.metadata.title.replaceAll('/', '_') + (action === 'save' ? '.bmepub' : '.epub');
            if (action === 'save') {
                lastSaved = project;
                host.notify('이 탭의 가상 프로젝트에 저장했습니다.');
            } else {
                preview(filePath, readingCopy(project, images), action === 'previewViewer');
                if (action === 'export') host.notify('가상 EPUB을 만들었습니다. 이 탭에서만 열 수 있습니다.');
            }
            return { revision, filePath };
        }
        if (action === 'readText') {
            const file = store.byId(2);
            if (!file) return unsupported();
            const lines = file.text?.split(/\r?\n/) || scenes.map(([, line]) => line);
            const text = lines.join('\n');
            return {
                document: { type: 'doc', content: lines.map(line => paragraph(line)) }, title: file.text ? file.title : '별의 항해자',
                name: file.text ? file.name : '별의 항해자.txt', sourceId: 'draft', encoding: 'UTF-8',
                characters: text.length, paragraphs: lines.length, preview: text.slice(0, 1550), chapterCount: 1,
            };
        }
        if (action === 'addAsset' && request.kind === 'image') {
            const index = [5, 3, 4, 9][imageNumber++ % 4];
            const asset = imageAsset(newId('a'), '표지 ' + index + '.png', store.art.sizes[index]);
            images.set(asset.id, { url: store.art.samples[index] });
            return { asset };
        }
        if (action === 'editImage' && images.has(assetId) && request.data?.length > 0 && request.data.length <= 20 * 1024 * 1024) {
            const data = request.data.slice();
            const mime = data[0] === 255 ? 'image/jpeg' : 'image/png';
            const asset = imageAsset(newId('a'), '편집한 이미지.png', data.length);
            if (mime === 'image/jpeg') Object.assign(asset, { mime, extension: 'jpg', name: '편집한 이미지.jpg' });
            images.set(asset.id, { url: URL.createObjectURL(new Blob([data], { type: mime })), data, mime });
            return { asset };
        }
        if (['cancel', 'close', 'finishUnload'].includes(action)) return {};
        return unsupported();
    }
    return async request => {
        try { return { ok: true, ...await act(request) }; }
        catch (error) {
            return { ok: false, error: { code: error.code || 'FILE_FAILED', message: error.message } };
        }
    };
}
