const series = [
    '도시의 밤', '달의 뒷면', '비행운', '평행선', '바다의 시간', '먼 곳의 등불', '유리 정거장', '비밀 정원',
    '열두 번째 우주', '다시 걷는 길', '그림자 숲', '두 개의 달', '은하 상점', '푸른 새벽', '내일의 편지', '달빛의 온도',
    '끝없는 여름', '고래의 꿈', '흰 모래 언덕', '우산을 빌려줄게', '초록 연필', '느린 여행', '도깨비 책방',
    '오후 세 시', '여섯 번째 섬', '무지개 마을', '생각의 조각', '비 오는 계절', '나무가 있는 집', '모래시계', '검은 고양이', '여름의 문',
];
export const number = value => String(value).padStart(2, '0');
const comicIds = [4, 8, 13, 16];
const samplePath = '/서재/정리 전/';

export function makeExamples(store) {
    const examples = { organizer: [], renamer: [], metadata: [] };
    const sources = new Map();
    function add(kind, id, path, params) {
        const file = store.byId(id);
        const name = path.split('/').at(-1);
        const ext = name.slice(name.lastIndexOf('.'));
        const title = name.slice(0, -ext.length);
        sources.set(path, {
            ...file, name, title, path, full_path: path, folder_path: path.slice(0, path.lastIndexOf('/')),
            ext, format: ext.slice(1).toUpperCase(), ...params,
        });
        examples[kind].push(path);
    }
    series.forEach((name, i) => {
        const amount = [4, 6, 3, 5, 8, 4, 2, 7][i % 8];
        const unit = i % 3 === 1 ? '화' : '권';
        const ext = ['zip', 'cbz', '7z', 'cbr'][i % 4];
        const parts = i % 4 === 1 ? 2 : 1;
        for (let part = 0; part < parts; part++) {
            const volumes = [];
            let size = 0;
            for (let j = part * 3; j < (parts === 1 ? amount : Math.min(amount, part * 3 + 3)); j++) {
                const suffix = i === 2 && j === 2 ? ' 외전' : '';
                const pages = [192, 206, 184, 175, 196][(i + j) % 5];
                const folder = (unit === '화' ? 'Ch_' : 'Vol_') + number(j + 1);
                size += pages * (.403 + i % 5 * .028 + j * .013);
                volumes.push({
                    original_path: name + '/' + folder, original_basename: folder, type: 'folder',
                    new_name: name + suffix + ' ' + number(j + 1) + unit, image_count: pages, spinoff_folder: !!suffix,
                });
            }
            const filename = `${name} ${number(part * 3 + 1)}-${number(parts === 1 ? amount : part * 3 + 3)}.${ext}`;
            add('organizer', comicIds[i % 4], samplePath + filename, {
                volumes, series: name, size: Math.round(size * 1048576),
            });
        }
    });
    for (let i = 0; i < 40; i++) {
        const group = Math.floor(i / 4);
        const name = series[group];
        const unit = group % 3 === 1 ? '화' : '권';
        const ext = ['cbz', 'zip', 'cbz', 'cbz', 'cbr', '7z', 'cbz'][i % 7];
        const pages = [192, 206, 184, 175, 216, 200, 188, 168][i % 8];
        const path = `/서재/만화/${name}/${name} ${number(i % 4 + 1)}${unit}.${ext}`;
        add('renamer', comicIds[group % 4], path, {
            series: name, pages, page_count: pages, size: Math.round(pages * (.449 + i % 4 * .022) * 1048576),
            missingPages: i % 9 === 2 ? '18, 19' : '',
        });
    }
    for (const id of [4, 8, 13, 16, 0, 2, 6, 27, 7, 11]) {
        const sample = store.byId(id);
        const count = id === 4 ? 4 : id === 8 ? 3 : 1;
        for (let index = 1; index <= count; index++) {
            const n = count === 1 ? 0 : index;
            const suffix = n ? ' ' + number(n) + (id === 8 ? '화' : '권') : '';
            const pages = sample.pages + (index - 1) * 4;
            const path = `/서재/메타데이터/${sample.title}/${sample.title}${suffix}${sample.ext}`;
            add('metadata', id, path, { pages, page_count: pages, sampleNumber: n, incomplete: n === 2 || n === 4 });
        }
    }
    examples['cover-editor'] = [];
    for (const id of [4, 8, 16, 0, 2, 6, 27]) {
        const sample = store.byId(id);
        const count = id === 4 ? 4 : id === 8 ? 3 : 1;
        for (let i = 0; i < count; i++) {
            const suffix = count > 1 ? ' ' + number(i + 1) + '권' : '';
            const path = `/서재/표지 편집/${sample.title}/${sample.title}${suffix}${sample.ext}`;
            const pages = sample.pages + i * 4;
            add('cover-editor', id, path, { pages, page_count: pages, size: sample.size + Math.round(i * 1.8 * 1048576) });
        }
    }
    return { examples, sources };
}

export function organizerItem(file) {
    const volumes = file.volumes || [{
        type: 'folder', image_count: file.pages, original_basename: 'Root_Files',
        original_path: 'Root_Files', new_name: file.title,
    }];
    return {
        id: file.path, name: file.name, filepath: file.path, series_title: file.series, checked: true,
        out_path: file.folder_path + '/' + file.series, size_mb: file.size / 1048576,
        volumes: volumes.map((v, i) => ({ ...v, id: file.path + ':' + i })),
    };
}

export function renamerItem(file, saved) {
    const entries = saved || Array.from({ length: file.page_count || 1 }, (_, i) => {
        const oldName = !i ? 'cover.jpg' : 'scan_' + String(i + (file.missingPages && i >= 18 ? 2 : 0)).padStart(4, '0') + '.jpg';
        return { originalPath: '원본/' + oldName, oldName, size_kb: 194 + (i * 17) % 307 };
    });
    return {
        id: file.path, filepath: file.path, name: file.name, checked: true,
        sizeMb: file.size / 1048576, count: entries.length, missingPages: saved ? '' : file.missingPages || '',
        entries: entries.map((entry, i) => ({ ...entry, id: file.path + ':' + i })),
    };
}

export function metadataItem(file, cover, saved) {
    const n = file.sampleNumber || 0;
    const audio = file.format === 'M4B';
    const comic = file.format === 'CBZ' || file.book_type === 'comic';
    const stamp = (comic || file.format === 'PDF') && !file.incomplete
        ? `2026-12-${n === 3 ? '12' : '16'} 1${file.id % 9}:2${file.id % 6}:0${n + 1}` : '';
    const title = {
        Title: file.title, Series: file.series, Volume: n && file.id !== 8 ? String(n) : file.volume,
        Number: n && file.id === 8 ? String(n) : '', PageCount: file.pages ? String(file.pages) : '',
    };
    const metadata = saved || (file.incomplete || file.format === 'TXT' ? title : {
        ...title, Writer: file.author, Publisher: file.publisher, Genre: file.genre,
        Tags: file.path.includes('/메타데이터/') ? (file.id === 4 ? '수사, 평행세계' : '') : file.tags, LanguageISO: 'ko', Year: '2025', Month: '11', Day: '12',
        Summary: file.summary || `${file.series}의 이야기를 담은 ${file.author}의 작품.`,
        CommunityRating: '4.5', Count: n ? (file.id === 4 ? '8' : '12') : '', Penciller: comic ? '서우진' : '',
        Manga: 'YesAndRightToLeft', BlackAndWhite: 'No', Format: 'Tankobon', AgeRating: '전체이용가',
        Characters: file.id === 4 ? '수인, 연우' : '', ComicZipModifiedDate: stamp,
        ...(audio ? { Album: file.title, AlbumArtist: file.author, TrackNumber: '1', TrackTotal: '5',
            DiscNumber: '1', DiscTotal: '1', Format: 'M4B', DurationSeconds: '7830', Bitrate: '128 kbps',
            SampleRate: '44.1 kHz', Codec: 'AAC', Container: 'MPEG-4', Channels: '2', MimeType: 'audio/mp4' } : {}),
        ...(file.format === 'PDF' ? { Creator: '편집부', Producer: 'PDF 1.7', PdfCreateDate: '2025-11-12', PdfModifyDate: '2026-12-16' } : {}),
    });
    return {
        id: file.path, path: file.path, filepath: file.path, name: file.name, group: file.series,
        checked: true, originalMetadata: { ...metadata }, metadata: { ...metadata },
        coverDataUrl: file.format === 'TXT' ? '' : cover, pageCount: file.pages,
        metadataWriteSupported: !['rar', 'cbr'].includes(file.ext.slice(1)),
        bookType: file.format === 'PDF' ? 'pdf' : file.book_type,
    };
}
