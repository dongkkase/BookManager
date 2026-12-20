// 고정한 가상 서재의 24권만 빌드에 넣고 나머지는 원본과 같은 순서로 생성한다.
export const DATA_VERSION = 'preview-2026-12-17.1';
export const BOOK_COUNT = 128640;
const words = [
    '골목 창문 편지 오후 계절 우리 강변 초여름',
    '은하 행성 차원 우주 궤도 시간 별자리 우주선',
    '저택 증인 기차 정원 서재 극장 그림자 미로',
    '도시 여행자 풍경 정거장 자화상 소년 건축가 거리',
    '왕국 마법사 기사 탑 요정 숲 성 용사',
    '학교 친구 방학 이웃 상점 식당 동네 자매',
    '사유 언어 역사 문화 문명 세계 기억 서사',
    '자연 생명 바다 행성계 지구 기계 관측소 빛',
    '회화 음악 연극 무대 조각 미술관 건축 색채',
    '아침 식탁 편지함 주방 하루 다락방 책장 산책',
    '섬 항구 지평선 해안 마을 언덕 호수 계곡',
].map(text => text.split(' '));
const prefixes = '가까운 깊은 검은 낮은 낯선 늦은 다른 다섯 달콤한 푸른 마지막 먼 모든 작은 붉은 빛나는 오래된 숨겨진 새로운 하얀 어느 잃어버린 로맨틱한 첫 조용한 차가운 초록빛 커다란 투명한 평행한 흐린 흔들리는'.split(' ');
const endings = '기록 지도 이야기 비밀 이름 풍경 기억 흔적'.split(' ');
const surnames = '김이박최정강조윤장임한오서신권황안송전홍유문손심';
const first = '서하예지주정시유도승수채은민재현태우연';
const last = '윤원아준연훈민영우현재진빈호림경은율';

export function createBookGenerator({ featured, folders, audio }) {
    const templates = folders.flatMap(root => root.children.filter(child => child.count).map(child =>
        featured.filter(book => book.folder === child.name)));
    const dates = [];
    return function bookAt(id) {
        if (!Number.isInteger(id) || id < 0 || id >= BOOK_COUNT) throw new RangeError('가상 도서 ID 오류');
        if (id < featured.length) return { ...featured[id] };
        if (id === audio.id) return { ...audio };
        const index = id - featured.length;
        const series = Math.floor(index / 184) * 23 + index % 23;
        const number = 8 - (Math.floor(index / 23) + series * 5) % 8;
        const key = series * 7823;
        const pattern = key % templates.length;
        const variant = Math.floor(key / templates.length);
        const group = templates[pattern];
        const sample = group[series % group.length];
        const theme = words[pattern][Math.floor(variant / prefixes.length) % 8];
        const ending = endings[Math.floor(variant / prefixes.length / 8) % endings.length];
        const title = `${prefixes[variant % prefixes.length]} ${theme}의 ${ending} ${number}권`;
        const author = surnames[key % surnames.length] + first[key % first.length] + last[Math.floor(key / surnames.length) % last.length];
        const percent = index % 4517 === 102 ? 10 + index % 80 : index % 29 === 4 ? 100 : 0;
        const day = id < 186 ? Math.floor(id * 14 / 186) : 14 + Math.floor((id - 186) / 90);
        const modified = dates[day] ??= new Date(Date.UTC(2026, 11, 17 - day)).toISOString().slice(0, 10).replaceAll('-', '.');
        return {
            incomplete: id % 17 === 0, marks: percent ? 1 + id % 4 : 0, rating: 0, id,
            title, author, genre: sample.genre, folder: sample.folder, format: sample.format,
            pages: 144 + index * 37 % 145 * 2, percent,
            mb: Math.round(sample.mb * (0.6 + index * 73 % 120 / 100) * 10) / 10,
            modified, publisher: sample.publisher, cover: id % 24,
            want: !percent && id % 773 === 14,
        };
    };
}

export function bookFolderPaths(folders) {
    return new Map(folders.flatMap(folder => folder.children.map(child =>
        [child.name, `/서재/${folder.name}/${child.name}`])));
}

export function bookPath(book, folders) {
    return `${folders.get(book.folder)}/${book.title}.${book.format.toLowerCase()}`;
}
