// Compare page choices after reflow without opening a window or a real book.
import {
    captureEpubReadingPosition,
    resolveEpubReadingPosition,
} from '../backup/legacy2/src/epubOriginalPagination.js';
import { resolveReadiveResumePage } from '../backup/legacy2/src/readiveViewerResume.js';

const words = ['가', '나', '라', '목표', '\u{20000}', '같은 글', 'A', '1 \n', '하늘', '민들레', '실험', '문장'];

function cases(reflow) {
    let seed = reflow ? 533123 : 912157;
    const next = limit => {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
        return seed % limit;
    };
    const sentence = () => Array.from({ length: 1 + next(9) }, () => words[next(words.length)]).join(' ');

    function paginate(rows) {
        const chars = Array.from(rows.join(''));
        const pages = [];
        for (let i = 0; i < chars.length;) {
            if (next(7) === 0) pages.push('');
            const count = 2 + next(25);
            pages.push(chars.slice(i, i + count).join(''));
            i += count;
        }
        return pages.length ? pages : rows.slice(0, 2 + next(rows.length - 1));
    }

    return Array.from({ length: 2048 }, (_, n) => {
        const chapter = n % 3 + 1;
        const kind = n % 8;
        const rows = Array.from({ length: 3 + next(8) }, (_, i) => {
            switch (kind) {
                case 0: return i === 0 ? '가'.repeat(60) : i % 2 ? '반복' : '앞';
                case 1: return sentence();
                case 2: return i % 2 ? '가가가가가' : '가가';
                case 3: return '';
                case 4: return i % 4 === 0 ? '이야기\n시작' : i % 3 ? '' : sentence();
                case 5: return i % 2 ? '앞 뒤' : sentence();
                case 6: return i % 3 ? ' \u{20000} 가' : '\t같은 글';
                default: return i % 3 ? '가'.repeat(next(32)) : '앞 뒤';
            }
        });
        const page = (text, chapterIndex) => ({ text, name: 'Text/' + chapterIndex + '.xhtml', chapterIndex });
        const layout = parts => [
            page('시작', chapter - 1),
            ...parts.map(text => page(text, chapter)),
            page('마지막', chapter + 1),
        ];
        const target = 1 + next(rows.length);
        const original = layout(rows);
        const position = captureEpubReadingPosition(original, target);
        const locator = {
            kind: 'epub-text',
            sourceOffset: rows.slice(0, target - 1).join('').length,
            sectionHref: original[target].name,
        };
        // Saved chapter indices and names may disagree after a book edit.
        if (n % 7 === 0) position.chapterIndex--;
        if (n % 9 === 1 && n % 7 !== 0) position.entryName = 'old';
        if (n % 5 === 0) position.textQuote = '없어진문장';
        if (n % 4 === 1) delete position.textQuote;
        if (kind === 2) position.textQuote = '가가';
        if (n % 6 === 3) position.chapterProgress = next(121) / 100;
        if (reflow && n % 9 === 0) delete position.chapterProgress;
        const pages = layout(reflow ? paginate(rows) : rows);
        const added = n % 2 === 1;
        return {
            target, added, position, locator,
            portable: resolveReadiveResumePage({ readiveLocator: locator }, {
                type: 'epub', pageCount: pages.length, epubPages: pages,
            }) + Number(added),
            chapters: pages.map(p => p.chapterIndex),
            rows: pages.map(p => p.text),
            expected: resolveEpubReadingPosition(pages, position) + Number(added),
        };
    });
}

process.stdout.write(JSON.stringify([cases(false), cases(true)]));
