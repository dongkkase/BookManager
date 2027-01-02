use super::*;

pub(in crate::preferences) struct Site {
    name: &'static str,
    pub(in crate::preferences) url: &'static str,
    tip: &'static str,
}

pub(super) const SOUND_SITES: usize = 3;

pub(in crate::preferences) const SITES: &[Site] = &[
    Site {
        name: "Myinstants", url: "https://www.myinstants.com/",
        tip: "버튼을 눌러 소리를 바로 들어 볼 수 있는 사운드보드입니다. 국가별 인기 순위에서 애니메이션·게임 효과음과 밈 사운드를 찾아 MP3로 받거나 공유할 수 있습니다.",
    },
    Site {
        name: "The Sounds Resource", url: "https://www.sounds-resource.com/",
        tip: "콘솔·PC·모바일 게임의 효과음을 게임별로 모은 자료실입니다. UI 클릭음부터 알림음, 캐릭터 음성, 스킬 효과음까지 레트로·인디 게임 분위기의 소리를 찾기 좋습니다.",
    },
    Site {
        name: "Soundbuttons", url: "https://soundbuttons.com/",
        tip: "색깔별 버튼으로 밈, 게임, 애니메이션, 리액션 사운드를 탐색하고 바로 재생하거나 다운로드할 수 있습니다.",
    },
    Site {
        name: "Tenor", url: "https://tenor.com/ko",
        tip: "애니메이션 장면과 캐릭터별 리액션 GIF를 찾기 좋습니다. 한국어 외에 영어나 일본어 로마자로 작품명·캐릭터명을 검색하면 더 많은 결과를 볼 수 있고, 다운로드 전에 자막도 넣을 수 있습니다.",
    },
    Site {
        name: "GIPHY", url: "https://giphy.com/",
        tip: "‘Anime’, ‘Otaku’나 작품명으로 공식·팬 제작 GIF와 배경이 투명한 움직이는 스티커를 찾을 수 있습니다. 방송 오버레이와 디스코드 이모지에도 활용하기 좋습니다.",
    },
    Site {
        name: "LottieFiles", url: "https://lottiefiles.com/kr",
        tip: "웹사이트·앱·방송 대기 화면에 쓰기 좋은 로딩 애니메이션과 모션 아이콘을 제공합니다. GIF, MP4, Lottie JSON 등의 형식 중 여기서는 GIF를 선택하세요.",
    },
    Site {
        name: "Ezgif", url: "https://ezgif.com/",
        tip: "애니메이션 클립이나 영상을 GIF로 변환하고 자르기, 속도 조절, 용량 압축까지 한 번에 할 수 있는 도구입니다. 워터마크 없이 나만의 움직이는 이미지를 만들 수 있습니다.",
    },
];

impl Desk {
    pub(in crate::preferences) fn media_fields(&self, group: Div, kind: Kind, cx: &Context<Self>) -> Div {
        let c = self.c;
        let p = &self.prefs;
        let (list, upload, caption, random, find, hint) = match kind {
            Kind::Image => (List::Loading, "이미지 업로드", "로딩 이미지", "로딩 이미지 랜덤 표시",
                "이미지 소스 찾기", "가로·세로 300픽셀 권장 · GIF, PNG, JPG, WebP · 파일당 최대 20MB"),
            Kind::Sound => (List::Sound, "알림음 업로드", "완료 알림 소리", "알림음 랜덤 재생",
                "알림음 소스 찾기", "MP3, WAV, OGG, FLAC, M4A · 파일당 최대 20MB"),
        };
        let action = PrefAction::Upload(kind);
        let field = row().w_full().min_h(px(42.)).gap(px(8.)).pl(px(12.)).pr(px(6.)).py(px(5.))
            .child(icon(if kind == Kind::Image { "ImageOutline" } else { "Music" }, 16., c.muted))
            .child(form::field_label(upload, c).flex_1())
            .child(center().gap(px(6.)).px(px(10.)).py(px(6.)).rounded(px(6.)).bg(rgb(c.tint))
                .child(icon("UploadCloud", 15., c.accent))
                .child(label(if p.media.busy == Some(kind) { "파일 확인 중..." } else { "파일 선택" }, 12., 550., c.accent)));
        let field = self.form_field(field, action, true);
        let mut input = col().flex_none().gap(px(5.));
        if let Some(i) = p.form.slot(action).filter(|_| !p.saving && p.media.busy.is_none()) {
            let button = self.preference_action_button(field, ("prefs-row", i), action, cx)
                .active(move |n| n.bg(rgb(c.tint)))
                .drag_over::<ExternalPaths>(move |n, _, _, _| n.bg(rgb(c.tint)).border_color(rgb(c.accent)));
            input = input.child(button);
        } else {
            input = input.child(field.opacity(0.55));
        }
        input = input.child(form::copy(hint, c).ml(px(2.)));
        if let Some((target, message)) = p.media.message && target == kind {
            input = input.child(form::copy(message, c).text_color(rgb(c.danger)));
        }

        let mut links = row().w_full().flex_wrap().gap(px(6.));
        for index in sources(kind) {
            let site = &SITES[index];
            let action = PrefAction::Source(index);
            let Some(slot) = p.form.slot(action) else { continue; };
            let domain = site.url.trim_start_matches("https://").trim_start_matches("www.").trim_end_matches('/');
            let link = row().gap(px(5.)).min_h(px(30.)).px(px(6.)).py(px(4.))
                .child(label(site.name, 12., 550., c.accent))
                .child(label(domain, 11., 400., c.muted))
                .child(icon("ArrowUpRight", 13., c.accent));
            let link = self.form_field(link, action, false);
            let link = self.preference_action_button(link, ("prefs-row", slot), action, cx);
            links = links.child(explain(link, site.tip, c));
        }
        let find = col().flex_none().gap(px(4.)).pt(px(10.)).border_t_1().border_color(rgb(c.line))
            .child(form::field_label(find, c)).child(links);
        group.child(input).child(self.form_select(list, caption, cx))
            .child(self.form_switch(PrefAction::Random(kind), p.draft.collection(kind).random, random,
                "직접 등록한 파일 중에서만 고릅니다. 등록한 파일이 없으면 기본값을 사용합니다.", cx))
            .child(find)
    }
}
