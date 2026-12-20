const palette = ['#264c60', '#7b3931', '#c9b68d', '#446447', '#584578', '#b46c42', '#213650', '#315563', '#723c50', '#335469', '#806349', '#47596e'];
const escape = text => String(text).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

export function generatedJacket({ id, title, author }) {
    const color = palette[id % palette.length];
    const style = id % 4;
    const series = title.replace(/ \d권$/, '');
    const lines = series.match(/.{1,8}(?:\s|$)|.{1,8}/gu)?.slice(0, 3) || [];
    const shape = style === 1 ? '<rect x="86" y="288" width="300" height="300" fill="#20171a" fill-opacity=".33" transform="rotate(-30 230 439)"/>'
        : style === 3 ? '<path d="M0 305L300 424V470H0Z" fill="white" fill-opacity=".15"/>'
            : `<circle cx="${style === 2 ? 312 : 228}" cy="395" r="147" fill="${color}" stroke="#fff" stroke-opacity=".32"/>`;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 450" width="600" height="900">
        <rect width="300" height="450" fill="${style === 2 ? '#eee4ce' : color}"/>
        <g stroke="#fff" stroke-opacity=".09" stroke-width="25">${shape}</g>${shape}
        <g fill="${style === 2 ? '#232324' : '#fffbee'}" font-family="serif">
            ${lines.map((line, i) => `<text x="33" y="${78 + i * 44}" letter-spacing="-1.8" font-weight="600" font-size="33">${escape(line.trim())}</text>`).join('')}
            <text x="33" y="${74 + lines.length * 44}" font-size="17">${escape(author)} 지음</text>
            <text x="33" y="420" font-size="21">${escape(title.slice(-2))}</text>
        </g></svg>`;
    return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}

export async function loadArt(seed) {
    const samples = [];
    const sizes = [];
    await Promise.all(['books.png', 'books2.png'].map(async name => {
        const image = new Image();
        image.src = './samples/' + name;
        await image.decode();
        await Promise.all(seed.coverTiles.filter(tile => tile.image === name).map(async tile => {
            const canvas = document.createElement('canvas');
            canvas.width = tile.w;
            canvas.height = tile.h;
            canvas.getContext('2d').drawImage(image, tile.x, tile.y, tile.w, tile.h, 0, 0, tile.w, tile.h);
            const blob = await new Promise(resolve => canvas.toBlob(resolve));
            if (!blob) throw new Error('표지를 열지 못했습니다.');
            sizes[tile.index] = blob.size;
            samples[tile.index] = URL.createObjectURL(blob);
        }));
    }));
    const recent = new Map();
    return {
        samples, sizes,
        cover(file) {
            if (!file) return '';
            if (file.cover) return file.cover;
            if (file.id < 24 || file.id === seed.audio.id) return samples[file.id === seed.audio.id ? 3 : file.id];
            if (!Number.isInteger(file.id)) return '';
            const key = file.id + ':' + file.title + ':' + file.author;
            if (!recent.has(key)) {
                if (recent.size >= 256) recent.delete(recent.keys().next().value);
                recent.set(key, generatedJacket(file));
            }
            return recent.get(key);
        },
        dispose() {
            recent.clear();
            samples.forEach(url => URL.revokeObjectURL(url));
        },
    };
}
