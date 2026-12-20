// Fictional text and chapter landmarks from the approved sample reader.
const titles = {
    epub: ["출항 전날", "사라진 지도", "바람이 온 방향", "수평선 너머", "별의 궤적", "돌아온 편지"],
    txt: ["돌아오는 길", "흔적", "어두운 산길", "거짓말", "오래된 사진", "안개 걷힌 아침"],
    comic: ["저녁 버스", "한밤의 편지", "아무도 모르게", "어느 골목에서", "도시의 소리", "첫차"],
    pdf: ["물이 시작된 곳", "잠수 연습", "파도의 이름", "여름 기록", "모래와 소금", "바다와 도시"],
};
const chapterStarts = {
    epub: [1, 48, 93, 159, 205, 276],
    txt: [1, 72, 118, 181, 264, 359],
    comic: [1, 37, 84, 106, 156, 183],
    pdf: [1, 42, 87, 131, 184, 235],
};
const prose = {
    epub: [
        "우리는 부두 끝에 놓인 파란 의자에 앉아 작은 배가 멀어지는 모습을 지켜보았다. 선장은 끝내 뒤를 돌아보지 않았다. 흰 돛이 몇 번 가볍게 부풀더니 곧 수평선의 한 점이 되었다.",
        "배가 떠나고 나서야 우리는 알았다. 별빛도 물결을 따라 흘러간다는 것을.",
        "“저 별은 지도를 그릴 때 쓰는 별이야.”",
        "지우가 검지로 하늘 한구석을 짚었다. 어제도 그 자리에 있었을 텐데, 눈여겨보기는 처음이었다. 지도 위에 없는 섬을 찾아 나선 사람들이 남긴 표식 같았다.",
        "오래전 할아버지의 수첩에서 본 그림이 떠올랐다. 단 한 번도 바다에 가 본 적이 없다는 사람이 그린 바다는 어째서 이토록 눈앞의 풍경과 닮았을까.",
        "해가 뜨기 전까지 우리는 나란히 앉아 두 개의 별이 서로 지나치는 순간을 기다렸다."
    ],
    txt: [
        "숲으로 들어가는 길은 하나뿐이었다. 그런데 눈 위에 찍힌 발자국은 모두 바깥쪽으로 향해 있었다. 밤새 내린 눈이 그 전의 흔적을 전부 지워 버린 모양이었다.",
        "“어제 이 문을 잠근 사람이 누구죠?”",
        "관리인은 대답 대신 내 손에 녹슨 열쇠를 쥐여 주었다. 작은 열쇠 끝에 달린 노란 꼬리표에는 힘을 주어 쓴 숫자 세 개가 보였다.",
        "분명 산장에는 방이 두 개였다. 나는 어젯밤 지도에 표시해 둔 산장 주위를 다시 살폈다. 소나무 뒤로 처마와 비슷한 검은 선이 보였다.",
        "나뭇가지에 걸린 눈이 툭, 하고 쏟아졌다. 문득 누군가 우리 뒤를 밟고 있다는 기분이 들었다.",
        "나는 손전등을 끄고 어둠 속에서 천천히 열을 세었다. 여덟, 아홉, 그리고 어딘가에서 문이 열리는 소리가 들렸다."
    ],
    pdf: [
        "고향의 바다는 내가 처음으로 몸을 띄운 수영장이었다. 한참을 걸어 들어가도 발이 닿던 모래밭 끝에서, 아버지는 늘 같은 말을 했다.",
        "물에 힘을 맡기는 것부터 배워야 한다고.",
        "나는 그 말이 다른 일에도 어울린다는 것을 한참 뒤에야 알았다. 잔잔한 아침 바다에 누워 어깨의 힘을 빼고, 귀를 지나가는 숨소리에 가만히 집중했다.",
        "물결이 내 이름을 한 번 부르고 지나갔다."
    ],
};

export function sectionFor(type, page) {
    const part = Math.max(0, chapterStarts[type].findLastIndex(start => start <= page));
    return { title: titles[type][part], part, start: chapterStarts[type][part] };
}

function paragraphs(type, page) {
    const lines = prose[type];
    const from = (page - sectionFor(type, page).start) % lines.length;
    return lines.slice(from).concat(lines.slice(0, from));
}

export function sampleExcerpt(file) {
    if (file.text) return file.text;
    const sample = ({ 0: 'epub', 2: 'txt', 6: 'pdf' })[file.id];
    if (sample) return [...titles[sample], ...prose[sample], file.summary].join(' ');
    return ['EPUB', 'PDF', 'TXT'].includes(file.format) ? file.summary : '';
}

export function textBook(file) {
    const blocks = [];
    for (let page = 1; page <= file.page_count; page++) {
        const { title, start, part } = sectionFor('txt', page);
        if (page === start) blocks.push(`제${part + 1}장 ${title}`);
        blocks.push(...paragraphs('txt', page));
    }
    return blocks.join('\n\n');
}

export function epubBook(file) {
    const toc = [];
    const chapters = Array.from({ length: file.page_count }, (_, index) => {
        const page = index + 1;
        const { title, start } = sectionFor('epub', page);
        const name = `OPS/page${page}.xhtml`;
        if (page === start) toc.push({ title, href: name, chapterIndex: index, depth: 0 });
        const lines = paragraphs('epub', page);
        const html = `<html lang="ko"><head><style>body{font:18px/1.9 serif;word-break:keep-all}h2{font-size:1.5em;margin-top:0}</style></head><body><h2>${title}</h2>${lines.map(text => '<p>' + text + '</p>').join('')}</body></html>`;
        return { name, title, text: lines.join('\n\n'), original: { html, resourceUrls: {} } };
    });
    return { chapters, toc, fonts: [], metadata: { title: file.title, creator: file.author, author: file.author } };
}

export function comicPages(file, pageUrl) {
    return Array.from({ length: file.page_count }, (_, index) => {
        const { title } = sectionFor('comic', index + 1);
        const name = title + '/' + String(index + 1).padStart(3, '0') + '.png';
        return { index, name, basename: name.split('/').pop(), pageUrl, mime: 'image/png' };
    });
}

// Six reusable page images keep the sample PDF small without shipping fonts or a second PDF library.
async function chapterImage(title) {
    const canvas = document.createElement('canvas');
    canvas.width = 1100;
    canvas.height = 1540;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#fffefa';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = '#396b7d';
    ctx.fillRect(128, 150, 56, 5);
    ctx.font = 'bold 55px serif';
    ctx.fillText(title, 128, 252);
    ctx.fillStyle = '#20333d';
    ctx.font = '32px serif';
    let y = 379;
    for (const text of prose.pdf) {
        let line = '';
        for (const word of text.split(' ')) {
            const joined = line ? line + ' ' + word : word;
            if (ctx.measureText(joined).width <= 844) line = joined;
            else {
                ctx.fillText(line, 128, y);
                y += 60;
                line = word;
            }
        }
        ctx.fillText(line, 128, y);
        y += 92;
    }
    const image = await new Promise(resolve => canvas.toBlob(resolve, 'image/jpeg', .89));
    if (!image) throw new Error('예시 문서를 만들지 못했습니다.');
    return new Uint8Array(await image.arrayBuffer());
}

export async function pdfBook(pageCount, createImage = chapterImage) {
    const parts = [];
    const offsets = [0];
    let size = 0;
    const emit = data => {
        parts.push(data);
        size += typeof data === 'string' ? data.length : data.byteLength;
    };
    const addObject = (...data) => {
        const id = offsets.length;
        offsets.push(size);
        emit(`${id} 0 obj\n`);
        data.forEach(emit);
        emit('\nendobj\n');
        return id;
    };
    emit('%PDF-1.4\n');
    addObject('<< /Type /Catalog /Pages 2 0 R >>');
    const firstPage = 3 + titles.pdf.length;
    const kids = Array.from({ length: pageCount }, (_, i) => `${firstPage + i * 2} 0 R`);
    addObject(`<< /Type /Pages /Count ${pageCount} /Kids [${kids.join(' ')}] >>`);
    for (const title of titles.pdf) {
        const image = await createImage(title);
        addObject(`<< /Type /XObject /Subtype /Image /Width 1100 /Height 1540 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${image.length} >>\nstream\n`,
            image, '\nendstream');
    }
    for (let page = 1; page <= pageCount; page++) {
        const imageId = 3 + sectionFor('pdf', page).part;
        const content = 'q 550 0 0 770 0 0 cm /Cover Do Q';
        addObject(`<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Cover ${imageId} 0 R >> >> /MediaBox [0 0 550 770] /Contents ${offsets.length + 1} 0 R >>`);
        addObject(`<< /Length ${content.length} >>\nstream\n${content}\nendstream`);
    }
    const xref = size;
    emit(`xref\n0 ${offsets.length}\n0000000000 65535 f \n`);
    for (const offset of offsets.slice(1)) emit(String(offset).padStart(10, '0') + ' 00000 n \n');
    emit(`trailer\n<< /Size ${offsets.length} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`);
    return new Blob(parts, { type: 'application/pdf' });
}

export const CLIP_DURATION = 120;

export function silentTrack() {
    const size = 8000 * CLIP_DURATION;
    const bytes = new Uint8Array(size + 44);
    const header = new DataView(bytes.buffer);
    const put = (offset, text) => bytes.set(new TextEncoder().encode(text), offset);
    put(0, 'RIFF');
    header.setUint32(4, size + 36, true);
    put(8, 'WAVEfmt ');
    header.setUint32(16, 16, true);
    for (const [offset, value] of [[20, 1], [22, 1], [32, 1], [34, 8]]) header.setUint16(offset, value, true);
    header.setUint32(24, 8000, true);
    header.setUint32(28, 8000, true);
    put(36, 'data');
    header.setUint32(40, size, true);
    bytes.fill(128, 44);
    return new Blob([bytes], { type: 'audio/wav' });
}
