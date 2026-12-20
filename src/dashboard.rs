use super::*;
use chrono::{Datelike, Local, NaiveDate};

const MINUTES: [usize; 17] = [28, 0, 66, 85, 0, 91, 80, 0, 83, 0, 34, 56, 27, 70, 46, 85, 62];
fn duration(n: usize) -> String {
    if n < 60 { format!("{n}분") } else { format!("{}시간 {}분", n / 60, n % 60) }
}

impl Desk {
    fn calendar_date(&mut self, year: i32, month: usize, day: usize) {
        self.year = year;
        self.month = month;
        self.day = day;
        if self.lib.local {
            let [books, minutes] = self.lib.activity.goals.get(&format!("{year:04}-{month:02}")).copied().unwrap_or_default();
            self.goals = [books, minutes];
        }
    }

    pub fn today(&mut self) {
        if self.lib.local {
            let now = Local::now().date_naive();
            self.calendar_date(now.year(), now.month() as usize, now.day() as usize);
        } else {
            self.calendar_date(2026, 12, 17);
            self.goals = [10, 1200];
        }
    }

    pub fn edit_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.form_error = None;
        self.pop(Menu::Goal, w, cx);
        let values = [self.goals[0].to_string(), format!("{:.3}", self.goals[1] as f64 / 60.)
            .trim_end_matches('0').trim_end_matches('.').to_owned()];
        for (field, value) in self.goal_inputs.iter().zip(values) {
            field.update(cx, |t, cx| t.set(&value, w, cx));
        }
        self.goal_inputs[0].focus_handle(cx).focus(w, cx);
    }

    pub fn save_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || self.menu != Menu::Goal { return; }
        let books = self.goal_inputs[0].read(cx).content.trim().parse::<usize>().ok().filter(|n| *n <= 1000);
        let hours = self.goal_inputs[1].read(cx).content.trim().parse::<f64>().ok().filter(|n| (0.0..=744.).contains(n));
        let (Some(books), Some(hours)) = (books, hours) else {
            self.form_error = Some("0~1,000권, 0~744시간 범위로 입력하세요.".into());
            cx.notify();
            return;
        };
        let goal = [books, (hours * 60.).round() as usize];
        let month = format!("{:04}-{:02}", self.year, self.month);
        let expected = self.lib.activity.goals.get(&month).copied();
        let shared = self.lib.shared.clone();
        self.saving_catalog = true;
        let task = cx.background_spawn(async move {
            if let Some(link) = shared { link.goal(&month, expected, goal)?; }
            Ok::<_, anyhow::Error>(month)
        });
        cx.spawn_in(w, async move |desk, cx| {
            let result = task.await;
            let _ = desk.update_in(cx, |s, w, cx| {
                s.saving_catalog = false;
                match result {
                    Ok(month) => {
                        s.goals = goal;
                        s.lib.activity.goals.insert(month.clone(), goal);
                        if s.lib.local && s.lib.shared.is_none() {
                            s.workspace.precise_goals.insert(month, goal);
                            s.workspace.changed = true;
                        }
                        s.menu = Menu::None;
                        s.focus.focus(w, cx);
                    }
                    Err(error) => s.form_error = Some(error.to_string()),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn book_cover(&self, id: usize, width: f32, height: f32, radius: f32) -> Div {
        let b = &self.lib.books[id];
        if let Some(image) = b.cover.and_then(|i| self.art.covers.get(i)).or_else(|| self.pictures.get(&id)?.as_ref())
        {
            return cover_photo(image.clone(), width, height, radius);
        }
        if self.lib.local {
            let styles = [
                (0xd9e6f5, 0x213d66),
                (0xdce9e3, 0x16504c),
                (0xf5e5d4, 0x784229),
                (0x3a4362, 0xfff2dc),
                (0xe7e1ef, 0x523966),
                (0x284b56, 0xf8dbaf),
            ];
            let tone = b.title.chars().fold(0, |x, ch| (x * 31 + ch as usize) % 6);
            let (paper, ink) = styles[tone];
            let mut jacket = col()
                .w(px(width))
                .h(px(height))
                .relative()
                .flex_none()
                .overflow_hidden()
                .rounded(px(radius))
                .bg(rgb(paper))
                .px(px(width * 0.13))
                .py(px(width * 0.14));
            for (ix, size) in [1.52, 1.38, 1.25].into_iter().enumerate() {
                jacket = jacket.child(
                    div()
                        .absolute()
                        .size(px(width * size))
                        .rounded_full()
                        .top(px(height * 0.47 + width * ix as f32 * 0.08))
                        .left(px(width * ix as f32 * 0.08))
                        .border_1()
                        .border_color(rgb(mix(paper, ink, 0.17)))
                        .when(ix == 2, |n| n.bg(rgb(mix(paper, ink, 0.15)))),
                );
            }
            return jacket
                .child(
                    div()
                        .absolute()
                        .left(px(width * 0.055))
                        .h_full()
                        .top_0()
                        .w(px(2.))
                        .bg(rgb(mix(paper, ink, 0.12))),
                )
                .child(line(b.format.to_string(), width * 0.087, 640., ink))
                .child(
                    div()
                        .mt(px(width * 0.09))
                        .max_h(px(height * 0.41))
                        .overflow_hidden()
                        .text_size(px(width * 0.137))
                        .line_height(px(width * 0.19))
                        .font_family("BM Reader 600")
                        .text_color(rgb(ink))
                        .child(b.title.clone()),
                )
                .child(grow())
                .child(icon("BookOpen", width * 0.125, ink));
        }
        let palette = [
            0x264c60, 0x7b3931, 0xc9b68d, 0x446447, 0x584578, 0xb46c42, 0x213650, 0x315563, 0x723c50, 0x335469,
            0x806349, 0x47596e,
        ];
        let color = palette[id % 12];
        let paper = id % 4 == 2;
        let ink = if paper { 0x232324 } else { 0xfffbee };
        let scale = width / 300.;
        let mut jacket = col()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .rounded(px(radius))
            .bg(rgb(if paper { 0xeee4ce } else { color }))
            .px(px(31. * scale))
            .pt(px(44. * scale));
        if width < 43. {
            return jacket.child(icon("BookOpen", width * 0.43, ink));
        }
        let name = b.title.split_whitespace().collect::<Vec<_>>();
        let last = name.last().copied().unwrap_or("");
        let series = last.ends_with('권') && last.chars().next().is_some_and(|c| c.is_numeric());
        let all = if series { name[..name.len() - 1].join(" ") } else { b.title.clone() };
        let mut lines = Vec::new();
        let mut current = String::new();
        for word in all.split_whitespace() {
            if current.chars().count() + word.chars().count() + 1 > 8 && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            for ch in word.chars() {
                if current.chars().count() == 8 {
                    lines.push(std::mem::take(&mut current));
                }
                current.push(ch);
            }
        }
        lines.push(current);
        let shape = match id % 4 {
            0 | 2 => dot(width * 0.98, color)
                .absolute()
                .border_1()
                .border_color(rgba(0xffffff58))
                .top(px(248. * scale))
                .left(px(if paper { 165. * scale } else { 81. * scale })),
            1 => div()
                .absolute()
                .bg(rgba(0x20171a54))
                .w(px(width * 1.3))
                .h(px(height * 0.52))
                .top(px(height * 0.61))
                .left(px(width * 0.16))
                .rounded_tl(px(width * 0.40)),
            _ => div()
                .absolute()
                .top(px(height * 0.67))
                .h(px(height * 0.48))
                .w(px(width * 1.4))
                .left(px(-width * 0.21))
                .bg(rgba(0xffffff29))
                .rounded_tr(px(width)),
        };
        jacket = jacket.child(shape);
        for text in lines.into_iter().take(3) {
            jacket = jacket
                .child(line(text, scale * 30., 650., ink).font_family("AppleMyungjo").line_height(px(scale * 44.)));
        }
        if !b.author.is_empty() {
            jacket = jacket.child(line(format!("{} 지음", b.author), scale * 17., 500., ink).mt(px(scale * 10.)));
        }
        jacket.child(
            line(if series { last.to_owned() } else { b.format.to_string() }, scale * 21., 600., ink)
                .absolute()
                .left(px(33. * scale))
                .bottom(px(24. * scale)),
        )
    }

    pub fn home(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.lib.local && self.lib.roots.is_empty() {
            let c = self.c;
            if self.pending {
                return center().flex_1().h_full().child(col().items_center().gap(px(14.))
                    .child(icon("LibraryBig", 36., c.accent))
                    .child(label("내 서재를 불러오고 있습니다", 21., 710., c.ink))
                    .child(label("처음 가져올 때는 도서 수에 따라 시간이 걸립니다.", 14., 520., c.muted)));
            }
            if !self.lib.offline.is_empty() {
                return center().flex_1().h_full().child(
                    col().w(px((self.width - self.left() - 48.).clamp(302., 540.))).gap(px(15.))
                        .child(icon("Folder", 32., c.accent))
                        .child(label("저장한 서재 폴더에 연결할 수 없습니다", 21., 710., c.ink))
                        .child(line(self.lib.offline[0].to_string_lossy().into_owned(), 13., 570., c.muted))
                        .child(label("드라이브나 네트워크 연결을 확인한 뒤 다시 시도하세요.", 13., 530., c.muted))
                        .child(row().gap(px(10.))
                            .child(button(chip("RefreshCw", "다시 연결", c), "reconnect", c, cx, Self::rescan))
                            .child(button(chip("LibraryBig", "라이브러리 관리", c), "manage-offline", c, cx,
                                |s, w, cx| s.pop(Menu::Libraries, w, cx))))
                );
            }
            return center().flex_1().h_full().child(
                col().w(px((self.width - self.left() - 48.).clamp(302., 610.))).gap(px(17.))
                    .child(row().gap(px(8.)).child(icon("LibraryBig", 18., c.accent))
                        .child(label("내 서재", 14., 660., c.accent)))
                    .child(line("어떤 책부터 읽을까요?", 27., 780., c.ink))
                    .child(label("책이나 폴더를 끌어 놓거나 아래에서 선택하세요.", 14., 520., c.muted))
                    .child(row().gap(px(12.))
                        .child(button(chip("FolderPlus", "폴더 추가", c), "first-folder", c, cx, Self::pick))
                        .child(button(chip("BookOpen", "책 열기", c), "first-book", c, cx, Self::pick_book)))
                    .child(hairline(c.line).my(px(6.)))
                    .when(profile::source().is_some_and(|p| p.join("library.db").is_file()), |el| {
                        el.child(button(chip("Database", "기존 BookManager 서재 가져오기", c), "first-import", c, cx, Self::import_catalog))
                    })
                    .child(button(chip("LayoutDashboard", "예제 서재 둘러보기", c), "first-demo", c, cx,
                        |s, w, cx| s.load(Vec::new(), w, cx)))
            );
        }
        if let Some(&id) = self.lib.reading.get(self.hero) {
            self.request_cover(id, w, cx);
        }
        let c = self.c;
        let available = self.width - self.left();
        let padding = (available * 0.03).clamp(18., 56.);
        let width = (available - 2. * padding - 11.).min(1640.);
        let wide = width > 790.;
        let gap = (available * 0.019).clamp(15., 28.).round();
        let height = (available * 0.235).clamp(260., 360.).round();
        let body_h = self.height - 91. - if self.audio.is_some() { 64. } else { 0. };
        let top = row()
            .w_full()
            .h(px(38.))
            .flex_none()
            .child(label("대시보드", if wide { 28. } else { 23. }, 810., c.ink))
            .child(grow())
            .child(button(square("FolderOpen", c).mr(px(7.)), "open-folder", c, cx, Desk::pick))
            .child(button(
                outline(c).h(px(38.)).rounded(px(9.)).px(px(13.)).child(icon("LibraryBig", 15., c.ink)).child(label(
                    "라이브러리 열기",
                    12.,
                    600.,
                    c.ink,
                )),
                "open-library",
                c,
                cx,
                |s, w, cx| s.pop(Menu::Libraries, w, cx),
            ));
        let rec_w = if !wide {
            width
        } else if width <= 960. {
            ((width - gap) / 2.4).round().max(325.)
        } else {
            ((width - gap) / 2.95).round().max(364.)
        };
        let hero_w = if wide { width - gap - rec_w } else { width };
        let first = if wide { row() } else { col() };
        let lead = first
            .gap(px(gap))
            .w_full()
            .flex_none()
            .mt(px(20.))
            .child(self.journey(hero_w, height, cx))
            .child(self.recommendations(rec_w, height, w, cx));
        let body = col()
            .w(px(width))
            .flex_none()
            .pt(px(24.))
            .pb(px(35.))
            .child(top)
            .child(lead)
            .child(self.totals(width, cx).mt(px(gap)))
            .child(self.shelf(0, width, gap, w, cx).mt(px(31.)))
            .child(self.keepsakes(width, gap, cx).mt(px(29.)))
            .child(self.shelf(1, width, gap, w, cx).mt(px(30.)))
            .child(self.journal(width, gap, cx).mt(px(30.)));
        col()
            .relative()
            .h_full()
            .flex_1()
            .min_w_0()
            .child(
                col()
                    .id("dashboard")
                    .size_full()
                    .items_center()
                    .pr(px(11.))
                    .overflow_y_scroll()
                    .track_scroll(&self.home_scroll)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(body),
            )
            .child(self.scroll_thumb(&self.home_scroll, body_h, 0, cx))
    }
    fn journey(&self, width: f32, height: f32, cx: &Context<Self>) -> Div {
        let pad = (width * 0.052).clamp(22., 45.).round();
        let max = width - pad * 2.;
        let mut hero = col()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(16.))
            .overflow_hidden()
            .bg(rgb(0x040e32))
            .shadow(shadow(0x10254210, 4., 17.))
            .child(img(self.art.sea.clone()).absolute().size_full().rounded(px(16.)).object_fit(ObjectFit::Cover))
            .child(div().absolute().size_full().rounded(px(16.)).bg(linear_gradient(
                90.,
                linear_color_stop(rgba(0x040e32c7), 0.25),
                linear_color_stop(rgba(0x040e3200), 0.84),
            )));
        let Some(&id) = self.lib.reading.get(self.hero) else {
            return hero.child(
                col()
                    .h_full()
                    .px(px(pad))
                    .pt(px(35.))
                    .pb(px(36.))
                    .child(row().gap(px(7.)).h(px(24.)).child(icon("BookOpen", 16., 0xffffff)).child(label(
                        "이어서 읽기",
                        13.,
                        590.,
                        0xffffff,
                    )))
                    .child(grow())
                    .child(line("아직 읽기 기록이 없습니다", 24., 700., 0xffffff))
                    .child(
                        line(
                            "서재에서 책을 열면 이곳에서 이어 읽을 수 있습니다.",
                            12.,
                            540.,
                            0xf1f3ff,
                        )
                        .mt(px(9.)),
                    )
                    .child(grow()),
            );
        };
        let b = &self.lib.books[id];
        let bar = 234_f32.min(max);
        let title = button(
            row()
                .gap(px(7.))
                .h(px(24.))
                .w(px(112.))
                .rounded(px(5.))
                .child(icon("BookOpen", 16., 0xffffff))
                .child(label("이어서 읽기", 13., 620., 0xffffff))
                .child(icon("ChevronRight", 12., 0xf0f3ff)),
            "reading",
            Colors::new(true, self.accent),
            cx,
            |s, w, cx| s.go(Route::Reading, w, cx),
        );
        let reading = row()
            .gap(px(7.))
            .h(px(38.))
            .flex_none()
            .child(button(
                center()
                    .h(px(38.))
                    .w(px(108.))
                    .gap(px(7.))
                    .rounded(px(9.))
                    .bg(rgb(0xffffff))
                    .child(icon("BookOpenText", 16., 0x101e39))
                    .child(label("계속 읽기", 13., 680., 0x101e39)),
                "resume",
                Colors::new(false, self.accent),
                cx,
                move |s, w, cx| s.read(id, w, cx),
            ))
            .child(button(
                center()
                    .size(px(38.))
                    .border_1()
                    .border_color(rgba(0xffffff63))
                    .rounded(px(9.))
                    .bg(rgba(0x06173677))
                    .child(icon("Info", 17., 0xffffff)),
                "continue-info",
                Colors::new(true, 0),
                cx,
                move |s, w, cx| s.pop(Menu::Book(id), w, cx),
            ));
        let intro = col()
            .h_full()
            .justify_center()
            .pl(px(pad))
            .w(px(width * 0.78))
            .child(title)
            .child(
                line(b.title.clone(), if width > 565. { 32. } else { 26. }, 840., 0xffffff)
                    .line_height(px(42.))
                    .mt(px(12.)),
            )
            .child(line(b.credit(), 14., 580., 0xf8faff).mt(px(8.)))
            .child(
                row()
                    .mt(px(18.))
                    .w(px(bar))
                    .h(px(20.))
                    .child(label(self.lib.position(id), 13., 540., 0xf4f6ff))
                    .child(grow())
                    .child(label(format!("{}%", b.percent), 13., 740., 0xffffff)),
            )
            .child(percentage(b.percent, bar, 5., 0xc7c4ff, 0xffffff47).mt(px(7.)))
            .child(reading.mt(px(19.)));
        hero = hero.child(intro);
        let count = self.lib.reading.len().min(3);
        if count > 1 {
            hero = hero.child(
                self.pager(0, count, self.hero, cx)
                    .absolute()
                    .bottom(px(16.))
                    .right(px(18.))
                    .bg(rgba(0x01122ec9))
                    .rounded_full()
                    .px(px(6.))
                    .h(px(32.)),
            );
        }
        hero
    }
    fn pager(&self, which: usize, n: usize, at: usize, cx: &Context<Self>) -> Div {
        let c = self.c;
        let light = which == 0;
        let color = if light { 0xffffff } else { c.muted };
        let change = move |s: &mut Desk, index: usize| match which {
            0 => s.hero = index,
            1 => s.suggestion = index,
            _ => s.quote = index,
        };
        let mut line = row().gap(px(if light { 4. } else { 6. })).h(px(26.)).child(click(
            center().size(px(24.)).child(icon("ChevronLeft", 14., color)),
            ("prev", which),
            cx,
            move |s, _, _| change(s, (at + n - 1) % n),
        ));
        for i in 0..n {
            let node = center().h(px(20.)).px(px(1.)).child(
                dot(
                    6.,
                    if light {
                        0xffffff
                    } else if i == at {
                        c.accent
                    } else {
                        mix(c.bg, c.muted, 0.5)
                    },
                )
                .when(at == i, |d| d.w(px(17.)))
                .when(light && i != at, |d| d.opacity(0.46)),
            );
            line = line.child(click(node, ("page-dot", which * 100 + i), cx, move |s, _, _| change(s, i)));
        }
        line.child(click(
            center().size(px(24.)).child(icon("ChevronRight", 14., color)),
            ("next", which),
            cx,
            move |s, _, _| change(s, (at + 1) % n),
        ))
    }
    fn recommendations(&mut self, width: f32, height: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let n = self.lib.suggestions.len();
        let wide = width > 351.;
        let pad = if wide { 24. } else { 16. };
        let title = row()
            .w_full()
            .gap(px(7.))
            .flex_none()
            .h(px(30.))
            .child(icon("Sparkles", 16., c.accent))
            .child(label("오늘의 추천", 17., 720., c.ink))
            .child(grow())
            .child(button(square("SlidersHorizontal", c).w(px(24.)), "rec-settings", c, cx, |s, w, cx| {
                s.pop(Menu::Recommendations, w, cx)
            }))
            .child(button(chip("Shuffle", "새로운 추천", c), "shuffle", c, cx, move |s, _, _| {
                if n > 0 {
                    s.suggestion = (s.suggestion + 1) % n;
                }
            }));
        let mut panel = card(c)
            .w(px(width))
            .h(px(height))
            .px(px(pad))
            .pt(px(18.))
            .pb(px(11.))
            .bg(linear_gradient(135., linear_color_stop(rgb(c.card), 0.), linear_color_stop(rgb(c.panel), 1.)))
            .child(title);
        let Some(&id) = self.lib.suggestions.get(self.suggestion) else {
            return panel.child(center().flex_1().child(label("표시할 도서가 없습니다.", 13., 550., c.muted)));
        };
        self.request_cover(id, w, cx);
        let b = &self.lib.books[id];
        let h = (height - 114.).min(200.);
        let pic = click(
            self.book_cover(id, h / 1.5, h, 7.).shadow(shadow(0x061d3d24, 4., 12.)),
            "rec-book",
            cx,
            move |s, w, cx| s.read(id, w, cx),
        );
        let summary = self.lib.summary(id)
            .unwrap_or_else(|| format!("{} · {}", self.lib.folders[b.folder].name, bytes(b.size)));
        let info = col()
            .flex_1()
            .justify_center()
            .gap(px(8.))
            .child(line(b.title.clone(), 18., 760., c.ink))
            .child(line(b.credit(), 12., 550., c.muted))
            .child(
                div()
                    .max_h(px(42.))
                    .overflow_hidden()
                    .text_size(px(12.))
                    .line_height(px(20.))
                    .text_color(rgb(c.muted))
                    .child(summary),
            )
            .child(click(
                row().gap(px(6.)).w(px(64.)).h(px(25.)).child(label("읽기", 13., 680., c.accent)).child(icon(
                    "ArrowRight",
                    14.,
                    c.accent,
                )),
                "read-rec",
                cx,
                move |s, w, cx| s.read(id, w, cx),
            ));
        panel = panel.child(row().flex_1().w_full().gap(px(16.)).child(pic).child(info));
        panel.child(center().relative().w_full().h(px(26.)).child(self.pager(1, n, self.suggestion, cx)).child(
            button(
                square(if self.autoplay { "Pause" } else { "Play" }, c).absolute().right_0().size(px(25.)),
                "play",
                c,
                cx,
                |s, _, _| s.autoplay = !s.autoplay,
            ),
        ))
    }
    fn totals(&self, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let compact = width <= 790.;
        let mut strip = col()
            .h(px(if compact { 146. } else { 82. }))
            .w_full()
            .flex_none()
            .rounded(px(16.))
            .bg(rgb(c.card))
            .border_1()
            .border_color(rgb(c.line))
            .shadow(shadow(0x10254208, 3., 13.))
            .overflow_hidden();
        let mut cells = row().flex_1().w_full();
        for (i, (title, name, color, value, route)) in [
            ("소장 도서", "LibraryBig", c.accent, self.lib.registered().len(), Route::All),
            ("최근 추가됨", "Clock3", c.accent, self.lib.added.len(), Route::Added),
            ("컬렉션", "Layers", c.good, self.lib.collections.len(), Route::Collections),
            ("읽고 싶은 책", "Bookmark", c.gold, self.lib.wishes(), Route::Want),
        ]
        .into_iter()
        .enumerate()
        {
            if compact && i == 2 {
                strip = strip.child(cells).child(hairline(c.line));
                cells = row().flex_1().w_full();
            } else if i != 0 {
                cells = cells.child(rule(c.line, 48.));
            }
            let cell = row()
                .h_full()
                .flex_1()
                .rounded(px(12.))
                .gap(px(if width > 900. { 15. } else { 9. }))
                .px(px(if width > 1000. { 27. } else { 10. }))
                .when(width > 420., |e| {
                    e.child(
                        center()
                            .size(px(45.))
                            .flex_none()
                            .rounded(px(14.))
                            .bg(rgb(mix(c.card, color, 0.106)))
                            .child(icon(name, 18., color)),
                    )
                })
                .child(col().min_w_0().child(line(title, 12., 530., c.muted)).child(
                    line(number(value), if width < 790. { 18. } else { 22. }, 750., c.ink).line_height(px(28.)),
                ))
                .when(width > 960. && i > 0, |e| e.child(grow()).child(icon("ChevronRight", 12., c.muted)));
            cells = cells.child(button(cell, ("count", i), c, cx, move |s, w, cx| s.go(route, w, cx)));
        }
        strip.child(cells)
    }
}

impl Desk {
    fn shelf(&mut self, index: usize, width: f32, gap: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let (title, route, list) = if index == 0 {
            ("최근 추가됨", Route::Added, &self.lib.added)
        } else {
            ("완독한 책", Route::Finished, &self.lib.finished)
        };
        let count = ((width + 24.) / 180.).round().clamp(2., 8.) as usize;
        let cw = (width - gap * (count - 1) as f32) / count as f32;
        let n = list.len();
        let offset = self.shelves[index] % n.max(1);
        let ids = list.iter().copied().cycle().skip(offset).take(count.min(n)).collect::<Vec<_>>();
        let mut heading = row().w_full().h(px(30.)).flex_none().child(label(title, 18., 740., c.ink)).child(grow());
        for (side, name) in ["ChevronLeft", "ChevronRight"].into_iter().enumerate() {
            heading =
                heading.child(button(square(name, c), ("shelf-move", index * 2 + side), c, cx, move |s, _, _| {
                    if n > count {
                        s.shelves[index] = if side == 0 { (offset + n - count) % n } else { (offset + count) % n };
                    }
                }));
        }
        heading = heading.child(rule(c.line, 14.).mx(px(11.))).child(button(
            row().h(px(28.)).gap(px(5.)).rounded(px(5.)).child(label("전체 보기", 13., 620., c.muted)).child(icon(
                "ChevronRight",
                12.,
                c.muted,
            )),
            ("shelf-link", index),
            c,
            cx,
            move |s, w, cx| s.go(route, w, cx),
        ));
        let mut books = row().items_start().gap(px(gap)).w_full().flex_none().mt(px(16.));
        if ids.is_empty() {
            books = books.child(center().w_full().h(px(116.)).rounded(px(12.)).bg(rgb(c.panel)).child(label(
                "이 폴더에 표시할 도서가 없습니다.",
                14.,
                560.,
                c.muted,
            )));
        }
        for (pos, id) in ids.into_iter().enumerate() {
            self.request_cover(id, w, cx);
            let b = &self.lib.books[id];
            let cover = self.book_cover(id, cw, cw * 1.5, 7.).shadow(shadow(0x05223828, 3., 6.));
            let hover = center()
                .absolute()
                .top(px(cw * 1.5 - 43.))
                .left_0()
                .right_0()
                .opacity(0.)
                .group_hover("dashboard-book", |e| e.opacity(1.))
                .child(
                    center()
                        .h(px(30.))
                        .w(px(69.))
                        .gap(px(5.))
                        .bg(rgba(0x071328d9))
                        .rounded_full()
                        .child(icon("BookOpen", 14., 0xffffff))
                        .child(label("읽기", 12., 630., 0xffffff)),
                );
            let node = col()
                .group("dashboard-book")
                .relative()
                .flex_none()
                .w(px(cw))
                .child(cover)
                .child(hover)
                .child(line(b.title.clone(), 15., 690., c.ink).mt(px(12.)).line_height(px(21.)))
                .child(line(b.credit(), 12., 510., c.muted).mt(px(4.)).line_height(px(19.)));
            books = books.child(
                click(node, ("shelf", index * 100 + pos), cx, move |s, w, cx| s.read(id, w, cx))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, _, w, cx| s.pop(Menu::Context(id), w, cx)),
                    ),
            );
        }
        col().flex_none().w_full().child(heading).child(books)
    }
    fn keepsakes(&self, width: f32, gap: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let wide = width > 824.;
        let card_w = if wide { (width - gap) * 0.5 } else { width };
        let heading = |title: &'static str, link: &'static str, name: &'static str| {
            row().h(px(30.)).w_full().child(label(title, 18., 720., c.ink)).child(grow()).child(button(
                row().gap(px(5.)).rounded(px(5.)).h_full().child(label(link, 13., 610., c.muted)).child(icon(
                    "ChevronRight",
                    12.,
                    c.muted,
                )),
                name,
                c,
                cx,
                move |s, w, cx| {
                    if name == "weekly-link" {
                        s.home_scroll.scroll_to_bottom();
                    } else {
                        s.go(Route::Notes, w, cx);
                    }
                },
            ))
        };
        let snapshot = self.lib.local.then_some(&self.lib.activity);
        let today = if snapshot.is_some() { Local::now().date_naive() } else { NaiveDate::from_ymd_opt(2026, 12, 17).unwrap() };
        let date = |i: usize| today - chrono::Duration::days(13 - i as i64);
        let minutes = |i: usize| snapshot.map_or_else(|| MINUTES[i + 3], |s| s.minutes(&date(i).to_string()));
        let sum = (7..14).map(minutes).sum::<usize>();
        let previous = (0..7).map(minutes).sum::<usize>();
        let peak = (7..14).map(minutes).max().unwrap_or(1).max(1);
        let trend = if snapshot.is_none() {
            "이전 7일 대비 +12%".into()
        } else if previous == 0 {
            format!("이전 7일 대비 +{sum}분")
        } else {
            format!("이전 7일 대비 {:+.0}%", sum as f64 / previous as f64 * 100. - 100.)
        };
        let mut chart = row().items_end().flex_1().w_full().gap(px(12.)).mt(px(12.));
        for i in 0..7 {
            let date = date(i + 7);
            let day = ["일", "월", "화", "수", "목", "금", "토"][date.weekday().num_days_from_sunday() as usize];
            let val = minutes(i + 7);
            let bar = col()
                .items_center()
                .justify_end()
                .flex_1()
                .gap(px(6.))
                .child(
                    div()
                        .w(px((card_w / 16.).min(33.)))
                        .rounded(px(6.))
                        .h(px(if snapshot.is_some() { val as f32 * 78. / peak as f32 } else { val as f32 * 0.86 }))
                        .bg(rgb(if i == 6 { c.accent } else { mix(c.card, c.accent, 0.31) })),
                )
                .child(label(day, 12., 550., c.muted));
            chart = chart.child(button(bar, ("weekday", i), c, cx, move |s, _, _| {
                s.calendar_date(date.year(), date.month() as usize, date.day() as usize);
                s.home_scroll.scroll_to_bottom();
            }));
        }
        let base = || card(c).h(px(238.)).w(px(card_w)).p(px(24.));
        let weekly = base()
            .child(heading("주간 독서 시간", "독서 기록", "weekly-link"))
            .child(
                row()
                    .w_full()
                    .mt(px(10.))
                    .gap(px(10.))
                    .child(label(if snapshot.is_some() { duration(sum) } else { "6시간 20분".into() }, 22., 720., c.ink))
                    .child(label(trend, 12., 600., c.good))
                    .child(grow())
                    .child(label(format!("{} – {}", date(7).format("%m.%d"), today.format("%m.%d")), 12., 520., c.muted)),
            )
            .child(chart);
        let mut quote = base().child(heading("내가 남긴 문장", "주석 보기", "quote-link"));
        let n = self.lib.notes.len();
        if n > 0 {
            let ix = if snapshot.is_some() { self.quote % n } else { (self.quote + 2) % n };
            let (id, note) = &self.lib.notes[ix];
            let b = &self.lib.books[*id];
            quote = quote
                .child(click(
                    col().justify_center().flex_1().overflow_hidden().child(icon("Quote", 17., c.accent)).child(
                        div()
                            .mt(px(7.))
                            .max_h(px(58.))
                            .overflow_hidden()
                            .text_color(rgb(c.ink))
                            .font_weight(FontWeight(560.))
                            .text_size(px(16.))
                            .line_height(px(27.))
                            .child(note.text.clone()),
                    ),
                    "passage",
                    cx,
                    move |s, w, cx| s.pop(Menu::Note(ix), w, cx),
                ))
                .child(
                    row()
                        .gap(px(10.))
                        .child(self.book_cover(*id, 28., 42., 3.))
                        .child(col().flex_1().child(line(b.title.clone(), 13., 660., c.ink)).child(line(
                            b.author.clone(),
                            12.,
                            500.,
                            c.muted,
                        )))
                        .child(self.pager(2, n, self.quote, cx)),
                );
        } else {
            quote = quote.child(col().flex_1().items_center().justify_center().gap(px(12.))
                .child(icon("Quote", 22., c.muted))
                .child(label("책을 읽으며 남긴 주석이 여기에 표시됩니다.", 13., 540., c.muted)));
        }
        let body = if wide { row() } else { col() };
        body.gap(px(gap)).flex_none().w_full().child(weekly).child(quote)
    }
    fn journal(&self, width: f32, gap: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let wide = width > 858.;
        let left = if wide { (width - gap) * 0.575 } else { width };
        let right = if wide { width - left - gap } else { width };
        let month = self.month;
        let year = self.year;
        let first = NaiveDate::from_ymd_opt(year, month as u32, 1).unwrap();
        let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
        let previous = first.checked_sub_months(chrono::Months::new(1)).unwrap();
        let count = (next - first).num_days() as usize;
        let start = first.weekday().num_days_from_sunday() as usize;
        let date = |day| format!("{year:04}-{month:02}-{day:02}");
        let snapshot = self.lib.local.then_some(&self.lib.activity);
        let selected = self.day.clamp(1, count);
        let time = |i: usize| {
            if let Some(s) = snapshot {
                s.minutes(&date(i+1))
            } else if month == 12 {
                MINUTES.get(i).copied().unwrap_or(0)
            } else if (i + month).is_multiple_of(4) {
                0
            } else {
                16 + (i * 29 + month * 7) % 83
            }
        };
        let active = (0..count).filter(|&i| time(i) > 0).count();
        let total = (0..count).map(time).sum::<usize>();
        let completed = if let Some(s) = snapshot {
            (1..=count).map(|i| s.completions.get(&date(i)).copied().unwrap_or_default()
                + s.local_completed.get(&date(i)).copied().unwrap_or_default()).sum()
        } else if month == 12 { 6 } else { active / 3 };
        let heading = row()
            .w_full()
            .h(px(30.))
            .gap(px(10.))
            .mb(px(16.))
            .child(label("독서 기록", 18., 720., c.ink))
            .child(grow())
            .child(button(outline(c).child(label("이번 달", 12., 560., c.muted)), "today", c, cx, |s, _, _| s.today()))
            .child(button(square("ChevronLeft", c), "prev-month", c, cx, move |s, _, _| {
                if previous.year() >= 1 { s.calendar_date(previous.year(), previous.month() as usize, 1) }
            }))
            .child(label(format!("{year}년 {month}월"), 15., 680., c.ink))
            .child(button(square("ChevronRight", c), "next-month", c, cx, move |s, _, _| {
                if next.year() <= 9999 { s.calendar_date(next.year(), next.month() as usize, 1) }
            }));
        let mut summary = row().w_full().h(px(51.)).mb(px(18.));
        for (i, (caption, text)) in
            [("독서 일수", format!("{active}일")), ("독서 시간", duration(total)), ("완독", format!("{completed}권"))]
                .into_iter()
                .enumerate()
        {
            if i != 0 {
                summary = summary.child(rule(c.line, 34.));
            }
            summary = summary.child(
                col()
                    .flex_1()
                    .items_center()
                    .child(label(caption, 12., 530., c.muted))
                    .child(label(text, 19., 720., c.ink)),
            );
        }
        let week = ["일", "월", "화", "수", "목", "금", "토"];
        let mut names = row().w_full().h(px(28.));
        for day in week {
            names = names.child(center().flex_1().child(label(day, 12., 590., c.muted)));
        }
        let mut calendar = card(c).p(px(24.)).w(px(left)).h(px(494.)).child(summary).child(names);
        for y in 0..(count + start).div_ceil(7) {
            let mut cells = row().w_full().flex_1().items_stretch().gap(px(5.)).mt(px(5.));
            for x in 0..7 {
                let d = y * 7 + x;
                if d < start || d >= count + start {
                    cells = cells.child(grow());
                    continue;
                }
                let day = d - start + 1;
                let min = time(day - 1);
                let color = if min == 0 { c.panel } else { mix(c.card, c.accent, (0.07 + min as f32 / 220.).min(0.6)) };
                let cell = col()
                    .flex_1()
                    .rounded(px(7.))
                    .border_1()
                    .border_color(rgb(if selected == day { c.accent } else { color }))
                    .bg(rgb(color))
                    .px(px(7.))
                    .py(px(4.))
                    .child(label(day.to_string(), 12., 650., c.ink))
                    .when(min > 0, |e| e.child(grow()).child(label(format!("{min}분"), 11., 540., c.ink)));
                cells = cells.child(button(cell, ("day", day), c, cx, move |s, _, _| s.day = day));
            }
            calendar = calendar.child(cells);
        }
        let mut key = row().justify_end().w_full().mt(px(12.)).gap(px(4.)).child(label("짧게", 11., 490., c.muted));
        for i in 1..=5 {
            key = key.child(dot(10., mix(c.card, c.accent, i as f32 / 10.)).rounded(px(3.)));
        }
        calendar = calendar.child(key.child(label("길게", 11., 490., c.muted)));
        let minutes = time(selected - 1);
        let mut daily = card(c).p(px(24.)).w_full().h(px(297.)).child(
            row()
                .gap(px(6.))
                .w_full()
                .mb(px(14.))
                .child(label(format!("{month}월 {selected}일"), 16., 700., c.ink))
                .child(label(format!("{}요일", week[(selected - 1 + start) % 7]), 13., 540., c.muted))
                .child(grow())
                .child(label(duration(minutes), 16., 710., c.accent)),
        );
        if minutes == 0 {
            daily = daily.child(center().flex_1().child(label("독서 기록이 없습니다.", 13., 530., c.muted)));
        }
        let remote = if selected.is_multiple_of(3) { 0 } else { (minutes as f32 * 0.22).round() as usize };
        let local = minutes - remote;
        let second = if local > 30 { (local as f32 * 0.34).round() as usize } else { 0 };
        let entries = if let Some(snap) = snapshot {
            let list = snap.entries_for_day(&date(selected));
            if list.is_empty() && minutes > 0 {
                daily = daily.child(center().flex_1().child(label("현재 서재 밖의 독서 기록입니다.", 13., 530., c.muted)));
            }
            list
        } else {
            [local - second, second, remote].into_iter().enumerate()
                .map(|(i, value)| ([0, 3, 4, 8][(selected + 3 + i) % 4], value)).collect()
        };
        for (i, (id, value)) in entries.into_iter().take(3).enumerate() {
            if value == 0 {
                continue;
            }
            let synced = i == 2 && snapshot.is_none();
            let b = &self.lib.books[id];
            let node = row()
                .h(px(69.))
                .rounded(px(6.))
                .w_full()
                .gap(px(11.))
                .child(if synced {
                    center().size(px(37.)).child(icon("Smartphone", 21., c.accent))
                } else {
                    self.book_cover(id, 37., 55., 4.)
                })
                .child(
                    col()
                        .flex_1()
                        .gap(px(3.))
                        .child(line(if synced { "Readive".into() } else { b.title.clone() }, 14., 640., c.ink))
                        .child(line(
                            if synced { "동기화한 일별 합계".into() } else { b.credit() },
                            12.,
                            510.,
                            c.muted,
                        )),
                )
                .child(label(duration(value), 13., 620., c.muted));
            daily = daily.child(button(node, ("day-book", i), c, cx, move |s, w, cx| {
                if synced {
                    s.message("가상 서재의 예시 독서 기록입니다.", cx);
                } else {
                    s.pop(Menu::Book(id), w, cx);
                }
            }));
        }
        let mut goals = card(c).p(px(24.)).w_full().h(px(197. - gap)).child(
            row().w_full().child(label("월간 목표", 16., 680., c.ink)).child(grow()).child(button(
                label("목표 수정", 12., 600., c.muted),
                "goal",
                c,
                cx,
                Self::edit_goal,
            )),
        );
        for (i, (title, value, goal, percent)) in [
            ("완독", format!("{completed}권"), format!("{}권", self.goals[0]), (completed * 100).checked_div(self.goals[0]).unwrap_or(0)),
            ("독서 시간", duration(total), duration(self.goals[1]), (total * 100).checked_div(self.goals[1]).unwrap_or(0)),
        ]
        .into_iter()
        .enumerate()
        {
            goals = goals
                .child(
                    row()
                        .w_full()
                        .mt(px(13.))
                        .mb(px(6.))
                        .gap(px(5.))
                        .child(label(title, 12., 530., c.muted))
                        .child(grow())
                        .child(label(value, 13., 670., c.ink))
                        .child(label(if self.goals[i] > 0 { format!("/ {goal}") } else { "목표 미설정".into() }, 12., 500., c.muted)),
                )
                .child(percentage(
                    percent.min(100) as u8,
                    right - 50.,
                    5.,
                    if i == 0 { c.accent } else { c.good },
                    (c.line << 8) | 255,
                ));
        }
        let panels = col().w(px(right)).flex_none().gap(px(gap)).child(daily).child(goals);
        let body = if wide { row() } else { col() };
        col().w_full().flex_none().child(heading).child(body.gap(px(gap)).child(calendar).child(panels))
    }
}
