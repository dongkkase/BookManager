use super::*;
use chrono::{Datelike, Local, NaiveDate};

mod journal;
mod layout;
mod onboard;
mod continue_reading;

const MINUTES: [usize; 17] = [28, 0, 66, 85, 0, 91, 80, 0, 83, 0, 34, 56, 27, 70, 46, 85, 62];
fn duration(n: usize) -> String {
    if n<60 {interface::format("{}분",&[&n.to_string()])}else{interface::format("{}시간 {}분",&[&(n/60).to_string(),&(n%60).to_string()])}
}

fn elapsed(seconds: usize) -> String {
    if (1..60).contains(&seconds) { interface::tr("1분 미만").into() } else { duration(seconds / 60) }
}

impl Desk {
    pub fn calendar_date(&mut self, year: i32, month: usize, day: usize) {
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
            let diameter = width * 1.12;
            for edge in [19., 11., 0.] {
                jacket = jacket.child(
                    div()
                        .absolute()
                        .size(px(diameter + 2. * edge))
                        .rounded_full()
                        .top(px(height * 1.32 - diameter - edge))
                        .left(px(width * 0.23 - edge))
                        .when(edge == 0., |n| n.bg(rgb(mix(paper, ink, 0.16))))
                        .when(edge > 0., |n| n.border_1().border_color(rgb(mix(paper, ink, 0.16)))),
                );
            }
            let content = width * 0.74;
            let caption = (content * 0.12).min(interface::size(11.));
            let title = (content * 0.19).min(interface::size(23.));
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
                .child(
                    div()
                        .font(interface::ui_font(600.))
                        .text_size(px(caption))
                        .line_height(px(caption * 1.5))
                        .text_color(rgb(ink))
                        .child(b.format.to_string()),
                )
                .child(
                    div()
                        .mt(px(content * 0.14))
                        .max_h(px(height * 0.41))
                        .line_clamp(4)
                        .text_size(px(title))
                        .line_height(px(title * 1.35))
                        .font(interface::ui_font(680.))
                        .text_color(rgb(ink))
                        .child(b.title.clone()),
                )
                .child(grow())
                .child(icon("BookOpen", content * 0.18, ink));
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
            jacket = jacket.child(line(interface::format("{} 지음",&[&b.author]), scale * 17., 500., ink).mt(px(scale * 10.)));
        }
        jacket.child(
            line(if series { last.to_owned() } else { b.format.to_string() }, scale * 21., 600., ink)
                .absolute()
                .left(px(33. * scale))
                .bottom(px(24. * scale)),
        )
    }

    pub fn home(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.prepare_daily(w,cx);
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
            if self.lib.shared.is_some() && self.lib.registrations.is_empty() {
                return self.welcome(w,cx);
            }
            return center().flex_1().h_full().child(
                col().w(px((self.width - self.left() - 48.).clamp(302., 610.))).gap(px(17.))
                    .child(row().gap(px(8.)).child(icon("LibraryBig", 18., c.accent))
                        .child(label("내 서재", 14., 660., c.accent)))
                    .child(line("어떤 책부터 읽을까요?", 27., 780., c.ink))
                    .child(label(if self.lib.shared.is_some() {"라이브러리 설정에 폴더를 추가하세요. 원본 파일은 현재 위치에 유지됩니다."} else {"책이나 폴더를 끌어 놓거나 아래에서 선택하세요."}, 14., 520., c.muted))
                    .child(row().gap(px(12.))
                        .child(button(chip("FolderPlus", "폴더 추가", c), "first-folder", c, cx, Self::library_setup))
                        .child(button(chip("BookOpen", "책 열기", c), "first-book", c, cx, Self::pick_book)))
                    .child(hairline(c.line).my(px(6.)))
                    .when(profile::source().is_some_and(|p| p.join("library.db").is_file()), |el| {
                        el.child(button(chip("Database", "기존 BookManager 서재 가져오기", c), "first-import", c, cx, Self::import_catalog))
                    })
                    .child(button(chip("LayoutDashboard", "예제 서재 둘러보기", c), "first-demo", c, cx,
                        |s, w, cx| s.load(Vec::new(), w, cx)))
            );
        }
        self.check_recent(cx);
        if self.lib.local {
            let date = format!("{:04}-{:02}-{:02}",self.year,self.month,self.day);
            for entry in self.lib.activity.entries_for_day(&date).into_iter().take(20) {
                if let Some(id) = entry.book { self.request_cover(id,w,cx); }
            }
        }
        if let Some(&id) = self.continuations().get(self.hero) {
            self.request_cover(id, w, cx);
        }
        let c = self.c;
        let available = self.width - self.left();
        let cards = layout::Lead::measure(available, interface::scale());
        let (width, gap) = (cards.width, cards.gap);
        let shelf_gap = (available * 0.0187).clamp(16., 31.);
        let section_gap = (available * 0.0255).clamp(20., 40.);
        let body_h = self.height - 91. - if self.audio.is_some() { 64. } else { 0. };
        let top = row()
            .w_full()
            .h(px(38.))
            .flex_none()
            .child(c.heading("대시보드", 28., 770.).truncate())
            .child(grow())
            .child(button(square("FolderOpen", c).mr(px(7.)), "open-folder", c, cx, Desk::pick))
            .child(button(
                outline(c).h(px(38.)).rounded(c.round(9.)).px(px(13.)).child(icon("LibraryBig", 15., c.ink)).child(label(
                    "라이브러리 열기",
                    12.,
                    560.,
                    c.ink,
                )),
                "open-library",
                c,
                cx,
                |s, w, cx| s.pop(Menu::Libraries, w, cx),
            ));
        let first = if cards.stacked { col() } else { row() };
        let lead = first
            .gap(px(gap))
            .w_full()
            .flex_none()
            .mt(px((available * 0.0165).clamp(14., 24.)))
            .child(self.journey(cards.journey_width, cards.journey_height, cards.journey_padding, cx))
            .child(self.recommendations(cards.recommendation, w, cx));
        let body = col()
            .w(px(width))
            .flex_none()
            .pt(px((available * 0.02).clamp(16., 30.)))
            .child(top)
            .when(self.lib.local && self.lib.registered().is_empty(),|node| node.child(
                row().mt(px(18.)).w_full().rounded(px(12.)).p(px(16.)).gap(px(12.)).bg(rgb(c.tint))
                    .child(icon("BookOpen",22.,c.accent))
                    .child(col().flex_1().min_w_0()
                        .child(line("등록한 서재에 표시할 책이 없습니다",15.,670.,c.ink))
                        .child(line("폴더에 책을 넣고 새로고침하거나 다른 폴더를 추가하세요.",12.,520.,c.muted)))
                    .child(button(outline(c).child(label("새로고침",12.,640.,c.accent)),"refresh-empty",c,cx,Self::rescan))
            ))
            .child(lead)
            .child(self.totals(&cards.totals, cards.stacked, cx).mt(px(gap)))
            .child(self.shelf(0, width, shelf_gap, w, cx).mt(px(section_gap)))
            .child(self.keepsakes(width, gap, w, cx).mt(px(section_gap)))
            .child(self.shelf(1, width, shelf_gap, w, cx).mt(px(section_gap)));
        let journal = self.journal(width,gap,cx).w(px(width)).mt(px(30.)).pb(px(35.));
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
                    .pr(px(10.))
                    .overflow_y_scroll()
                    .track_scroll(&self.home_scroll)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(body)
                    .child(journal),
            )
            .child(self.scroll_thumb(&self.home_scroll, body_h, 0, cx))
    }
    fn journey(&self, width: f32, height: f32, pad: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let max = (width - pad * 2.).max(1.);
        let mut hero = col()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(c.card_radius())
            .overflow_hidden()
            .bg(rgb(0x040e32))
            .shadow(shadow(0x10254210, 4., 17.))
            .child(img(self.art.sea.clone()).absolute().size_full().rounded(c.card_radius()).object_fit(ObjectFit::Cover))
            .child(div().absolute().size_full().rounded(c.card_radius()).bg(linear_gradient(
                90.,
                linear_color_stop(rgba(0x040e32c7), 0.25),
                linear_color_stop(rgba(0x040e3200), 0.84),
            )));
        let Some(&id) = self.continuations().get(self.hero) else {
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
                    .child(line(if self.lib.activity.resume.is_none() { "최근 읽은 책을 확인하고 있습니다" }
                        else { "아직 읽기 기록이 없습니다" }, 24., 700., 0xffffff))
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
        let heading = interface::size((max * 0.05).clamp(24., 40.));
        let bar = interface::size(234.).min((max * 0.5).max(interface::size(130.))).min(max);
        let title = button(
            row()
                .gap(px(7.))
                .h(px(24.))
                .w(px(112.))
                .rounded(px(5.))
                .child(icon("BookOpen", 16., 0xffffff))
                .child(label("이어서 읽기", 13., 570., 0xf2f5ff))
                .child(icon("ChevronRight", 12., 0xf0f3ff)),
            "reading",
            Colors::new(true, self.accent),
            cx,
            |s, w, cx| s.go(Route::Recent, w, cx),
        );
        let reading = row()
            .gap(px(7.))
            .h(px(38.))
            .flex_none()
            .child(button(
                center()
                    .h(px(38.))
                    .min_w(px(108.)).px(px(12.))
                    .gap(px(7.))
                    .rounded(c.round(9.))
                    .bg(rgb(0xffffff))
                    .child(icon("BookOpenText", 16., 0x101e39))
                    .child(label("계속 읽기", 13., 580., 0x101e39)),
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
                    .rounded(c.round(9.))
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
            .w(px((max * 0.67).max(180.).min(max) + pad))
            .child(title)
            .child(
                div()
                    .w_full()
                    .line_clamp(2)
                    .font(interface::ui_font(780.))
                    .text_size(px(heading))
                    .text_color(rgb(0xffffff))
                    .line_height(px(heading * 1.26))
                    .max_h(px(heading * 2.52))
                    .mt(px(12.))
                    .child(b.title.clone()),
            )
            .child(line(b.credit(), 14., 450., 0xeef2ff).mt(px(9.)))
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
        let count = self.continuations().len();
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
        let change = move |s: &mut Desk, index: usize, w:&mut Window, cx:&mut Context<Self>| match which {
            0 => s.hero = index,
            _ => {
                s.change_daily(index,cx);
                s.daily.focus.focus(w,cx);
            }
        };
        let mut line = row().gap(px(if light { 4. } else { 6. })).h(px(26.)).child(click(
            center().size(px(24.)).child(icon("ChevronLeft", 14., color)),
            ("prev", which),
            cx,
            move |s, w, cx| change(s, (at + n - 1) % n,w,cx),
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
            line = line.child(click(node, ("page-dot", which * 100 + i), cx, move |s, w, cx| change(s, i,w,cx)));
        }
        line.child(click(
            center().size(px(24.)).child(icon("ChevronRight", 14., color)),
            ("next", which),
            cx,
            move |s, w, cx| change(s, (at + 1) % n,w,cx),
        ))
    }
    fn recommendations(&mut self, layout: layout::Recommendation, w: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let n = self.lib.suggestions.len();
        let layout::Recommendation {width, height, pad, top, artwork, gap} = layout;
        let shuffle=if width>=pad*2.+84.+[190.,227.,239.][interface::current()]*interface::scale() {
            chip("Shuffle","새로운 추천",c)
        }else{square("Shuffle",c).bg(rgb(c.tint))};
        let title = row()
            .w_full()
            .gap(px(7.))
            .flex_none()
            .h(px(30.))
            .child(icon("Sparkles", 16., c.accent))
            .child(c.heading("오늘의 추천", 17., 720.).truncate())
            .child(grow())
            .child(button(square("SlidersHorizontal", c).w(px(24.)).when(self.daily.filtered(),|n|n.bg(rgb(c.tint))), "rec-settings", c, cx, |s, w, cx| {
                s.open_preferences(w,cx)
            }))
            .child(button(shuffle.when(self.daily.loading(),|d|d.opacity(0.5)),
                "shuffle", c, cx, Self::shuffle_daily));
        let mut panel = card(c).id("today-recommendation").track_focus(&self.daily.focus)
            .on_hover(cx.listener(|s,hover:&bool,_,_|s.daily.hover(*hover)))
            .when(self.daily.focus.is_focused(w),|d|d.border_color(rgb(c.accent)))
            .w(px(width))
            .h(px(height))
            .px(px(pad))
            .pt(px(top))
            .pb(px(12.))
            .bg(linear_gradient(138., linear_color_stop(rgb(c.card), 0.25), linear_color_stop(rgb(mix(c.card,c.accent,0.04)), 1.)))
            .child(title);
        let Some(&id) = self.lib.suggestions.get(self.suggestion) else {
            let text=if self.daily.loading() {"미독 도서를 찾고 있습니다…"} else {"추천할 미독 첫 권이나 단독권이 없습니다."};
            return panel.child(center().flex_1().child(col().items_center().gap(px(12.)).child(label(text,13.,550.,c.muted))
                .when(!self.daily.loading(),|node|node.child(button(chip("SlidersHorizontal","추천 취향 조절",c),
                    "edit-empty-recommendations",c,cx,Self::open_preferences)))));
        };
        self.request_cover(id, w, cx);
        for index in 0..n {
            self.request_cover(self.lib.suggestions[index],w,cx);
        }
        let b = &self.lib.books[id];
        let cover = artwork.min(150.);
        let poster=self.book_cover(id,cover,cover*1.5,7.).relative().shadow(shadow(0x061d3d24,4.,12.))
            .child(self.daily.anchor()).child(self.preview.anchor());
        let pic=if self.has_picture(id) {
            click(poster,"rec-book",cx,move|s,w,cx|s.preview_cover(id,cover::Source::Daily,w,cx)).into_any_element()
        } else {poster.into_any_element()};
        let summary = self.lib.summary(id).filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| interface::tr("매일, 읽지 않은 첫 권이나 단독권을 최대 8권 추천합니다.").to_owned());
        let info = col()
            .flex_1()
            .min_w_0()
            .justify_center()
            .child(line(b.title.clone(), 18., 720., c.ink))
            .child(line(b.credit(), 12., 450., c.muted).mt(px(6.)))
            .child(
                div()
                    .mt(px(9.))
                    .mb(px(6.))
                    .line_clamp(2)
                    .max_h(px(interface::size(41.)))
                    .text_size(px(interface::size(12.)))
                    .line_height(px(interface::size(20.)))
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
        panel = panel.child(row().flex_1().w_full().gap(px(gap))
            .child(center().w(px(artwork)).flex_none().child(pic)).child(info));
        panel.child(center().relative().w_full().h(px(24.)).flex_none().child(self.pager(1, n, self.suggestion, cx)).child(
            button(
                square(if self.autoplay { "Pause" } else { "Play" }, c).absolute().right_0().size(px(25.)),
                "play",
                c,
                cx,
                |s, w, cx| {s.autoplay = !s.autoplay;s.focus.focus(w,cx);},
            ),
        ))
    }
    fn totals(&self, size: &layout::Totals, stacked: bool, cx: &Context<Self>) -> Div {
        let c = self.c;
        let rows = if stacked { 2. } else { 1. };
        let mut strip = col()
            .h(px(18. + rows * size.row_height))
            .py(px(8.))
            .w_full()
            .flex_none()
            .rounded(c.card_radius())
            .bg(c.surface(c.card))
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
            if stacked && i == 2 {
                strip = strip.child(cells);
                cells = row().flex_1().w_full();
            }
            let cell = row()
                .relative()
                .h_full()
                .flex_1()
                .rounded(px(12.))
                .gap(px(size.gap))
                .px(px(size.inset))
                .when(i != 0 && !(stacked && i == 2), |e| {
                    e.child(rule(c.line, size.row_height - 16.).absolute().left_0().top(px(8.)))
                })
                .when(size.icon > 0., |e| {
                    e.child(
                        center()
                            .size(px(size.icon))
                            .flex_none()
                            .rounded(px(13.))
                            .bg(rgb(mix(c.card, color, 0.1)))
                            .child(icon(name, 19., color)),
                    )
                })
                .child(col().flex_1().gap(px(size.row_gap))
                    .child(line(title, 12., 490., c.muted))
                    .child(line(number(value), size.value, 690., c.ink)
                        .line_height(px(interface::size(size.value) * 1.3))))
                .when(i > 0, |e| e.child(icon("ChevronRight", 14., c.muted)));
            cells = cells.child(button(cell, ("count", i), c, cx, move |s, w, cx| s.go(route, w, cx)));
        }
        strip.child(cells)
    }
}

impl Desk {
    fn shelf(&mut self, index: usize, width: f32, gap: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let (title, route, list) = if index == 0 {
            ("최근 추가됨", Route::Added, if self.lib.local { &self.lib.activity.latest } else { &self.lib.added })
        } else {
            ("완독한 책", Route::Finished, &self.lib.finished)
        };
        let count = layout::columns(width, interface::size(13.));
        let cw = (width - gap * (count - 1) as f32) / count as f32;
        let (ids, actions) = layout::shelf(list, self.shelves[index], count);
        let mut heading = row().w_full().h(px(30.)).flex_none().child(c.heading(title, 19., 630.)).child(grow());
        if let Some(targets) = actions {
            for (side,name) in ["ChevronLeft","ChevronRight"].into_iter().enumerate() {
                let at = targets[side];
                heading = heading.child(button(square(name,c),("shelf-move",index*2+side),c,cx,move |s,_,_| s.shelves[index]=at));
            }
            heading = heading.child(rule(c.line,14.).mx(px(11.)));
        }
        heading = heading.child(button(
            row().h(px(28.)).gap(px(5.)).rounded(px(5.)).child(label("전체 보기",13.,570.,c.muted))
                .child(icon("ChevronRight",12.,c.muted)),
            ("shelf-link",index),c,cx,move |s,w,cx| s.go(route,w,cx),
        ));
        let mut books = row().items_start().gap(px(gap)).w_full().flex_none().mt(px(16.));
        if ids.is_empty() {
            books = books.child(center().w_full().h(px(116.)).rounded(px(12.)).bg(rgb(c.panel)).child(label(
                if index==0 { "서재에 추가한 책이 여기에 표시됩니다." } else { "완독한 책이 여기에 표시됩니다." },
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
                .child(line(b.title.clone(), 15., 605., c.ink).mt(px(13.)).line_height(px(interface::size(20.4))))
                .child(line(b.credit(), 12.5, 415., c.caption()).mt(px(4.)).line_height(px(interface::size(19.))));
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
    fn keepsakes(&mut self, width: f32, gap: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let wide = width > 824.;
        let card_w = if wide { (width - gap) * 0.5 } else { width };
        let heading = |title: &'static str, link: &'static str, name: &'static str| {
            row().h(px(30.)).w_full().child(c.heading(title, 18., 720.)).child(grow()).child(button(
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
                        s.today();
                        s.calendar_focus.focus(w,cx);
                        s.home_scroll.scroll_to_item(1);
                    } else {
                        s.go(Route::Notes, w, cx);
                    }
                },
            ))
        };
        let snapshot = self.lib.local.then_some(&self.lib.activity);
        let today = if snapshot.is_some() { Local::now().date_naive() } else { NaiveDate::from_ymd_opt(2026, 12, 17).unwrap() };
        let date = |i: usize| today - chrono::Duration::days(13 - i as i64);
        let seconds = |i: usize| snapshot.map_or_else(|| MINUTES[i + 3] * 60, |s| s.seconds(&date(i).to_string()));
        let sum = (7..14).map(seconds).sum::<usize>();
        let previous = (0..7).map(seconds).sum::<usize>();
        let peak = (7..14).map(seconds).max().unwrap_or(0).max(1).div_ceil(1200) * 1200;
        let trend = if snapshot.is_none() {
            interface::tr("이전 7일 대비 +12%").to_owned()
        } else if previous == 0 {
            interface::tr("이전 7일 기록 없음").to_owned()
        } else {
            interface::format("이전 7일 대비 {}%", &[&format!("{:+.0}",sum as f64 / previous as f64 * 100. - 100.)])
        };
        let mut chart = row().items_end().flex_1().w_full().gap(px(12.)).mt(px(12.));
        for i in 0..7 {
            let date = date(i + 7);
            let day = interface::weekday(date.weekday().num_days_from_sunday() as usize);
            let val = seconds(i + 7);
            let bar = col()
                .items_center()
                .justify_end()
                .flex_1()
                .gap(px(6.))
                .child(
                    div()
                        .w(px((card_w / 16.).min(33.)))
                        .rounded(px(6.))
                        .h(px(if val == 0 { 2. } else { (val as f32 * 78. / peak as f32).max(4.) }))
                        .bg(rgb(if i == 6 { c.accent } else { mix(c.card, c.accent, 0.31) })),
                )
                .child(label(day.to_owned(), 12., 550., c.muted));
            chart = chart.child(button(bar, ("weekday", i), c, cx, move |s, w, cx| {
                s.calendar_date(date.year(), date.month() as usize, date.day() as usize);
                s.calendar_focus.focus(w,cx);
                s.home_scroll.scroll_to_item(1);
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
                    .child(label(if snapshot.is_some() { elapsed(sum) } else { "6시간 20분".into() }, 22., 720., c.ink))
                    .child(label(trend, 12., 600., if sum >= previous && previous != 0 { c.good } else { c.muted }))
                    .child(grow())
                    .child(label(format!("{} – {}", date(7).format("%m.%d"), today.format("%m.%d")), 12., 520., c.muted)),
            )
            .child(chart);
        let quote = base().child(heading("내가 남긴 문장", "주석 보기", "quote-link"))
            .child(self.passage_content(card_w,w,cx));
        let body = if wide { row() } else { col() };
        body.gap(px(gap)).flex_none().w_full().child(weekly).child(quote)
    }

}
