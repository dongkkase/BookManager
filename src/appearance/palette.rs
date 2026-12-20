//! Legacy swatches in stable native storage order. The first eight indices were
//! saved as numbers by earlier native profiles. PICKS is the 16-column UI order.
pub struct Tone {
    pub key: &'static str,
    pub label: &'static str,
    pub swatch: u32,
    pub accent: [u32; 2],
    pub tint: [u32; 2],
}

const fn tone(key: &'static str, label: &'static str, swatch: u32, light: [u32; 2], dark: [u32; 2]) -> Tone {
    Tone { key, label, swatch, accent: [light[0], dark[0]], tint: [light[1], dark[1]] }
}

// Precomputed with appAppearance.js accentTones, including its five original pairs.
pub const TONES: [Tone; 64] = [
    tone("blue", "블루", 0x407afa, [0x175ac5, 0xe4efff], [0x8fbaff, 0x1c385f]),
    tone("indigo", "인디고", 0x5763eb, [0x4b55ca, 0xe8e9f8], [0xa8aef5, 0x2a3243]),
    tone("mint", "민트", 0x28c59c, [0x00755f, 0xd8f3e9], [0x66e2bf, 0x183e38]),
    tone("rose", "로즈", 0xf3488e, [0xb22e61, 0xffe6f0], [0xff9bc3, 0x52273d]),
    tone("orange", "오렌지", 0xff9e3e, [0x8a5521, 0xf0e9e2], [0xff9e3e, 0x392f24]),
    tone("green", "그린", 0x36bc68, [0x20713e, 0xe2ede6], [0x5ac883, 0x1d3630]),
    tone("purple", "퍼플", 0xcf5aef, [0x913fa7, 0xf1e6f4], [0xe199f5, 0x342e43]),
    tone("graphite", "흑연", 0x92979e, [0x5d6165, 0xeaeaeb], [0xb1b4b9, 0x2b3339]),
    tone("snow", "스노우", 0xffffff, [0x616161, 0xeaeaea], [0xffffff, 0x393f45]),
    tone("tangerine", "탄제린", 0xff8449, [0x944d2a, 0xf1e8e3], [0xff9a6a, 0x392e2c]),
    tone("amber", "앰버", 0xffb634, [0x954b07, 0xfff0d7], [0xffc16d, 0x503719]),
    tone("honey", "허니", 0xffc442, [0x7a5e20, 0xeeeae2], [0xffc442, 0x393525]),
    tone("gold", "골드", 0xedcf33, [0x6d5f17, 0xeceae1], [0xedcf33, 0x363722]),
    tone("lemon", "레몬", 0xdcda26, [0x656411, 0xebebe0], [0xdcda26, 0x333920]),
    tone("lime", "라임", 0xb9d31d, [0x59650e, 0xe9ebe0], [0xb9d31d, 0x2d381f]),
    tone("leaf", "새잎", 0x91cb45, [0x4b6a24, 0xe8ece3], [0x91cb45, 0x263625]),
    tone("grass", "잔디", 0x69be53, [0x3d6e30, 0xe6ece4], [0x7bc668, 0x22362b]),
    tone("jade", "비취", 0x28c17b, [0x177047, 0xe1ece7], [0x46ca8d, 0x193632]),
    tone("emerald", "에메랄드", 0x15ba8b, [0x0d7053, 0xe0ece9], [0x44c8a2, 0x193635]),
    tone("lagoon", "라군", 0x20b6aa, [0x136d66, 0xe0eceb], [0x4dc5bb, 0x1a353a]),
    tone("teal", "틸", 0x1ea7a1, [0x146e6a, 0xe0ecec], [0x66c3bf, 0x1f353a]),
    tone("salmon", "살몬", 0xffa387, [0x855546, 0xefe9e7], [0xffa387, 0x393031]),
    tone("peach", "피치", 0xffb986, [0x7a5940, 0xeee9e6], [0xffb986, 0x393331]),
    tone("apricot", "살구", 0xffc996, [0x755c45, 0xedeae7], [0xffc996, 0x393633]),
    tone("wheat", "밀빛", 0xf5d59b, [0x6c5e44, 0xeceae7], [0xf5d59b, 0x373834]),
    tone("butter", "버터", 0xf6e292, [0x6c6340, 0xecebe6], [0xf6e292, 0x373a33]),
    tone("vanilla", "바닐라", 0xefe596, [0x64603f, 0xebeae6], [0xefe596, 0x363b33]),
    tone("pear", "배", 0xd3e88b, [0x5d663d, 0xeaebe6], [0xd3e88b, 0x313b31]),
    tone("matcha", "말차", 0xb4d887, [0x566841, 0xe9ebe6], [0xb4d887, 0x2c3931]),
    tone("pistachio", "피스타치오", 0xa1d697, [0x4d6748, 0xe8ebe7], [0xa1d697, 0x293833]),
    tone("sage", "세이지", 0x8fc68d, [0x4a6749, 0xe7ebe7], [0x8fc68d, 0x263632]),
    tone("clover", "클로버", 0x80d698, [0x406b4c, 0xe6ece8], [0x80d698, 0x233834]),
    tone("seafoam", "바다거품", 0x88dfb4, [0x416b56, 0xe6ece9], [0x88dfb4, 0x243a38]),
    tone("aqua", "아쿠아", 0x75daba, [0x386959, 0xe5ece9], [0x75daba, 0x213939]),
    tone("celadon", "청자", 0x75c8b5, [0x3d685e, 0xe6ebea], [0x75c8b5, 0x213639]),
    tone("opal", "오팔", 0x79d5cc, [0x3d6b66, 0xe6eceb], [0x79d5cc, 0x22383c]),
    tone("turquoise", "터쿼이즈", 0x00c6cd, [0x006b6f, 0xdeecec], [0x05c7ce, 0x0e363d]),
    tone("cyan", "시안", 0x00bfea, [0x006b83, 0xdeecef], [0x0fc3eb, 0x103542]),
    tone("sky", "스카이", 0x29adfc, [0x196897, 0xe1ebf1], [0x54bdfd, 0x1c3445]),
    tone("azure", "애저", 0x4393ff, [0x2c61a8, 0xe4eaf4], [0x7fb6ff, 0x233345]),
    tone("iris", "아이리스", 0x7c74ff, [0x5954b8, 0xe9e9f6], [0xb0acff, 0x2b3145]),
    tone("violet", "바이올렛", 0x925bfb, [0x5742d4, 0xebe9ff], [0xb4a6ff, 0x363058]),
    tone("orchid", "오키드", 0xb458f0, [0x8541b2, 0xefe6f5], [0xd49ef6, 0x312f44]),
    tone("magenta", "마젠타", 0xe948cc, [0xa3328f, 0xf3e4f0], [0xf295e1, 0x362d40]),
    tone("fuchsia", "푸시아", 0xf556ac, [0xa23972, 0xf3e5ed], [0xf993ca, 0x382d3c]),
    tone("raspberry", "라즈베리", 0xf9436b, [0xb3304d, 0xf5e4e8], [0xfc96ac, 0x382d37]),
    tone("poppy", "양귀비", 0xfa5356, [0xaf3a3c, 0xf5e5e6], [0xfc989a, 0x382e34]),
    tone("coral", "코랄", 0xff6d5d, [0xa3463c, 0xf3e7e6], [0xff998e, 0x392e32]),
    tone("ice", "아이스", 0x83dce3, [0x3f6a6d, 0xe6ecec], [0x83dce3, 0x243940]),
    tone("frost", "서리", 0x80d1ed, [0x3d6472, 0xe6ebed], [0x80d1ed, 0x233742]),
    tone("glacier", "빙하", 0x82c3fa, [0x446582, 0xe7ebef], [0x82c3fa, 0x233544]),
    tone("denim", "데님", 0x87b5f7, [0x496285, 0xe7ebef], [0x89b6f7, 0x253344]),
    tone("periwinkle", "페리윙클", 0x95adff, [0x53618f, 0xe9eaf0], [0x99b0ff, 0x273245]),
    tone("mist", "안개", 0xa2a7ef, [0x5b5e86, 0xeaeaef], [0xabb0f1, 0x2a3243]),
    tone("lavender", "라벤더", 0xb1a2fe, [0x635b8e, 0xebeaf0], [0xb6a8fe, 0x2c3045]),
    tone("lilac", "라일락", 0xc3a5fa, [0x695987, 0xece9ef], [0xc3a5fa, 0x2e3044]),
    tone("wisteria", "등나무", 0xd6a4f4, [0x6f557f, 0xece9ee], [0xd6a4f4, 0x323043]),
    tone("mauve", "모브", 0xe4a9e7, [0x775878, 0xede9ed], [0xe4a9e7, 0x343141]),
    tone("blossom", "벚꽃", 0xf1a5d9, [0x7d5671, 0xeee9ed], [0xf1a5d9, 0x36303f]),
    tone("pink", "핑크", 0xf89fc6, [0x815367, 0xefe9eb], [0xf89fc6, 0x372f3b]),
    tone("petal", "꽃잎", 0xf9a4b2, [0x81555d, 0xefe9ea], [0xf9a4b2, 0x383038]),
    tone("blush", "홍조", 0xf59a9f, [0x845356, 0xefe9e9], [0xf59a9f, 0x372e35]),
    tone("melon", "멜론", 0xfcaaa1, [0x835854, 0xefe9e9], [0xfcaaa1, 0x383135]),
    tone("flamingo", "플라밍고", 0xffad95, [0x80574b, 0xeee9e8], [0xffad95, 0x393133]),
];

pub const PICKS: [usize; 64] = [
    8, 9, 4, 10, 11, 12, 13, 14, 15, 16, 5, 17, 18, 2, 19, 20,
    7, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
    36, 37, 38, 39, 0, 1, 40, 41, 42, 6, 43, 44, 3, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
];

pub struct Tile {
    pub width: f32,
    pub ratio: f32,
    pub svg: [&'static [u8]; 2],
}

pub struct Background {
    pub key: &'static str,
    pub label: &'static str,
    pub tile: Option<Tile>,
}

macro_rules! motif {
    ($key:literal, $label:literal, $width:literal, $ratio:expr) => {
        Background {
            key: $key,
            label: $label,
            tile: Some(Tile {
                width: $width,
                ratio: $ratio,
                svg: [
                    include_bytes!(concat!("../../assets/patterns/light/", $key, ".svg")),
                    include_bytes!(concat!("../../assets/patterns/dark/", $key, ".svg")),
                ],
            }),
        }
    };
}

pub const WORLD: usize = 20;
pub const BACKGROUNDS: [Background; 35] = [
    Background { key: "plain", label: "단색", tile: None },
    Background { key: "dots", label: "도트", tile: None },
    Background { key: "cross", label: "십자", tile: None },
    Background { key: "grid", label: "모눈종이", tile: None },
    Background { key: "blueprint", label: "설계도", tile: None },
    Background { key: "linen", label: "사선", tile: None },
    Background { key: "ruled", label: "노트", tile: None },
    Background { key: "rings", label: "물결", tile: None },
    Background { key: "weave", label: "직조", tile: None },
    Background { key: "confetti", label: "별가루", tile: None },
    Background { key: "halo", label: "헤일로", tile: None },
    Background { key: "horizon", label: "수평선", tile: None },
    Background { key: "spotlight", label: "독서등", tile: None },
    Background { key: "clouds", label: "구름", tile: None },
    Background { key: "dusk", label: "해거름", tile: None },
    Background { key: "meadow", label: "초원", tile: None },
    Background { key: "ocean", label: "심해", tile: None },
    Background { key: "aurora", label: "오로라", tile: None },
    Background { key: "prism", label: "프리즘", tile: None },
    Background { key: "sunset", label: "노을", tile: None },
    motif!("kr-dancheong", "연화 단청", 190., 1.),
    motif!("kr-jogakbo", "비단 조각보", 254., 224. / 256.),
    motif!("kr-kkotsal", "소슬꽃살", 140., 83.138 / 144.),
    motif!("us-ohio-star", "오하이오 스타", 214., 1.),
    motif!("us-fraktur", "펜실베이니아 새와 꽃", 270., 202. / 284.),
    motif!("us-deco", "맨해튼의 밤", 133., 192. / 124.),
    motif!("jp-seigaiha", "세이가이하", 88., 56. / 104.),
    motif!("jp-asanoha", "아사노하", 118., 83.138 / 144.),
    motif!("jp-ume", "매화 가지", 294., 240. / 320.),
    motif!("cn-cloud", "여의 구름", 245., 184. / 264.),
    motif!("cn-leiwen", "청동 뇌문", 114., 1.),
    motif!("cn-peony", "청화 모란", 260., 216. / 296.),
    motif!("fr-jouy", "주이의 전원", 364., 340. / 400.),
    motif!("fr-lys", "플뢰르 드 리스", 130., 160. / 148.),
    motif!("fr-nouveau", "파리의 아이리스", 182., 276. / 196.),
];
