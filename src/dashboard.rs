use super::*;
use chrono::{Datelike, Local, NaiveDate};

mod journal;
mod goal;
mod layout;
mod onboard;
mod continue_reading;
pub(crate) use continue_reading::Journey;
mod jackets;
mod lettering;

const MINUTES: [usize; 17] = [28, 0, 66, 85, 0, 91, 80, 0, 83, 0, 34, 56, 27, 70, 46, 85, 62];
fn duration(n: usize) -> String {
    if n<60 {interface::format("{}분",&[&n.to_string()])}else{interface::format("{}시간 {}분",&[&(n/60).to_string(),&(n%60).to_string()])}
}

fn elapsed(seconds: usize) -> String {
    if (1..60).contains(&seconds) { interface::tr("1분 미만").into() } else { duration(seconds / 60) }
}

impl Desk {
    fn select_day(&mut self, day: usize) {
        if self.day != day {
            self.day_scroll.set_offset(point(px(0.), px(0.)));
            self.day = day;
        }
    }

    pub fn calendar_date(&mut self, year: i32, month: usize, day: usize) {
        if self.year != year || self.month != month {
            self.day_scroll.set_offset(point(px(0.), px(0.)));
            self.editing_goal = false;
            self.goal_error = None;
        }
        self.year = year;
        self.month = month;
        self.select_day(day);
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
        if self.pending || self.saving_catalog { return; }
        self.editing_goal = true;
        self.goal_error = None;
        let values = [self.goals[0].to_string(), (self.goals[1] as f64 / 60.).to_string()];
        for (field, value) in self.goal_inputs.iter().zip(values) {
            field.update(cx, |t, cx| t.set(&value, w, cx));
        }
        self.goal_inputs[0].focus_handle(cx).focus(w, cx);
        cx.on_next_frame(w, |s, w, cx| { s.show_goal_input(w, cx); cx.notify(); });
        cx.notify();
    }

    pub fn save_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || !self.editing_goal { return; }
        let books = self.goal_inputs[0].read(cx).content.trim().parse::<usize>().ok().filter(|n| *n <= 1000);
        let hours = self.goal_inputs[1].read(cx).content.trim().parse::<f64>().ok().filter(|n| (0.0..=744.).contains(n));
        let (Some(books), Some(hours)) = (books, hours) else {
            self.goal_error = Some("0~1,000권, 0~744시간 범위로 입력하세요.".into());
            self.goal_inputs[usize::from(books.is_some())].focus_handle(cx).focus(w, cx);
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
                        s.finish_goal(w, cx);
                    }
                    Err(error) => s.goal_error = Some(error.to_string()),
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
            let tone = jackets::tone(b);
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
            return jacket
                .child(lettering::cover(b.title.clone(), b.format.clone(), content, ink))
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

    pub(crate) fn last_library(&self) -> Option<usize> {
        let imported = self.lib.snapshot.as_ref();
        let saved = self.workspace.last_library[usize::from(imported.is_some())].as_deref()
            .or_else(|| imported?.display.browse.last_selected_library.as_deref());
        saved.and_then(|p| self.lib.directory(p)).filter(|id| self.lib.roots.contains(id))
            .or_else(|| self.lib.roots.first().copied())
    }

    pub fn home(&mut self, focused: bool, w: &mut Window, cx: &mut Context<Self>) -> Div {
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
        let top = row()
            .w_full()
            .h(px(38.))
            .flex_none()
            .child(c.heading("대시보드", 28., 770.).truncate())
            .child(grow())
            .child(explain(button(square("FolderOpen", c).mr(px(7.)), "open-folder", c, cx, Desk::edit_path), "경로 이동", c))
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
                |s, w, cx| {
                    if let Some(id) = s.last_library() { s.open_library_root(id, w, cx); }
                },
            ));
        let first = if cards.stacked { col() } else { row() };
        let lead = first
            .gap(px(gap))
            .w_full()
            .flex_none()
            .mt(px((available * 0.0165).clamp(14., 24.)))
            .child(self.journey(cards.journey_width, cards.journey_height, cards.journey_padding, w, cx))
            .child(self.recommendations(cards.recommendation, focused, w, cx));
        let body = col()
            .w(px(width))
            .flex_none()
            .pt(px((available * 0.02).clamp(16., 30.)))
            .child(top)
            .when(self.lib.local && self.lib.registered().is_empty(), |node| node.child(
                row().mt(px(gap)).w_full().rounded(c.card_radius()).py(px(14.)).px(px(20.)).gap(px(12.)).bg(rgb(c.panel))
                    .child(icon("BookOpen", 25., c.accent))
                    .child(col().flex_1().min_w_0().gap(px(4.))
                        .child(c.heading("라이브러리를 채워 보세요", 16., 680.))
                        .child(label("표시할 도서가 없습니다. 라이브러리 설정에서 등록한 폴더와 검색 인덱스를 확인하세요.", 12., 500., c.muted)))
                    .child(button(outline(c).child(label("라이브러리 설정", 12., 590., c.ink))
                        .child(icon("ChevronRight", 14., c.muted)), "empty-library-settings", c, cx, Self::open_library_settings))
            ))
            .child(lead)
            .child(self.totals(&cards.totals, cards.stacked, cx).mt(px(gap)))
            .when(!self.lib.activity.latest.is_empty() || !self.lib.local && !self.lib.added.is_empty(),
                |body| body.child(self.shelf(0, width, shelf_gap, w, cx).mt(px(section_gap))))
            .child(self.keepsakes(width, gap, w, cx).mt(px(section_gap)))
            .child(self.shelf(1, width, shelf_gap, w, cx).mt(px(section_gap)));
        let journal = self.journal(width, gap, w, cx).w(px(width)).mt(px(30.)).pb(px(35.))
            .child(row().w_full().items_start().gap(px(8.)).mt(px(26.)).pt(px(16.)).border_t_1().border_color(rgb(c.line))
                .child(icon("FolderOpen", 16., c.muted))
                .child(label("소장 도서와 최신 도서는 현재 등록된 라이브러리를 기준으로 표시합니다.", 12., 500., c.muted)));
        let page = col().id("dashboard").size_full().items_center().pr(px(10.)).overflow_y_scroll()
            .child(body).child(journal);
        self.scroll_region(page, &self.home_scroll, 0, cx).h_full()
    }
    fn journey(&mut self, width: f32, height: f32, pad: f32, w: &mut Window, cx: &mut Context<Self>) -> Div {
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
            .shadow(shadow(0x10254210, 4., 17.));
        let current = self.continuations().get(self.hero).copied();
        let artwork = current.filter(|_| self.hero > 0).and_then(|id| self.picture_for(id));
        let (background, frame) = self.journey.update(current, artwork, (width, height), w, cx);
        if let (Some(id), Some(image)) = (current, background) {
            let poster = (width * 0.25).min(145.);
            hero = hero
                .child(img(image).absolute().size_full().rounded(c.card_radius()).object_fit(ObjectFit::Cover))
                .child(self.dashboard_cover(id, poster).absolute().right(px(width * 0.09))
                    .top(px(height * 0.46 - poster * 0.75)).shadow(shadow(0x00000044, 10., 24.)));
        } else {
            hero = hero
                .child(img(self.art.sea.clone()).absolute().size_full().rounded(c.card_radius()).object_fit(ObjectFit::Cover))
                .child(div().absolute().size_full().rounded(c.card_radius()).bg(linear_gradient(
                    90.,
                    linear_color_stop(rgba(0x040e32c7), 0.25),
                    linear_color_stop(rgba(0x040e3200), 0.84),
                )));
        }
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
        let title = explain(title, "최근 읽은 50개 항목 중 아직 다 읽지 않은 책을 먼저 보여줍니다.", c);
        let Some(id) = current else {
            return hero.child(
                col()
                    .h_full()
                    .px(px(pad))
                    .pt(px(35.))
                    .pb(px(36.))
                    .child(title)
                    .child(grow())
                    .child(line(if self.lib.activity.resume.is_none() { "최근 읽은 책을 확인하고 있습니다" }
                        else { "아직 읽기 기록이 없습니다" }, 24., 700., 0xffffff))
                    .child(
                        line(
                            "책을 열면 이곳에서 다시 찾고 이어서 읽을 수 있습니다.",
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
        let audio = self.lib.path(id).is_some_and(|path| audio::supports(&path));
        let action = match (b.percent, audio) {
            (0, _) => "책 열기",
            (_, true) => "계속 듣기",
            _ => "계속 읽기",
        };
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
                    .child(label(action, 13., 580., 0x101e39)),
                "resume",
                Colors::new(false, self.accent),
                cx,
                move |s, w, cx| s.read(id, w, cx),
            ))
            .child(explain(button(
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
                move |s, w, cx| s.resume_details(id, w, cx),
            ), "최근 읽은 책 상세 정보", c));
        let mut text = col().w_full().relative().left(px(8. * (1. - frame))).opacity(0.6 + 0.4 * frame)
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
            .child(line(b.credit(), 14., 450., 0xeef2ff).mt(px(9.)));
        if b.percent > 0 {
            let (position, percent) = self.lib.progress_label(id);
            text = text.child(row().mt(px(18.)).w(px(bar)).h(px(20.))
                .child(label(position, 13., 540., 0xf4f6ff))
                .child(grow())
                .child(label(format!("{percent}%"), 13., 740., 0xffffff)))
                .child(percentage(percent, bar, 5., 0xc7c4ff, 0xffffff47).mt(px(7.)));
        }
        let intro = col()
            .h_full()
            .justify_center()
            .pl(px(pad))
            .w(px((max * 0.67).max(180.).min(max) + pad))
            .child(title)
            .child(text)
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
        let change = move |s: &mut Desk, index: usize, backwards: bool, w:&mut Window, cx:&mut Context<Self>| match which {
            0 => s.hero = index,
            _ => {
                s.change_daily(index, backwards, cx);
                s.daily.focus.focus(w,cx);
            }
        };
        let mut line = row().gap(px(if light { 4. } else { 6. })).h(px(26.)).child(click(
            center().size(px(24.)).child(icon("ChevronLeft", 14., color)),
            ("prev", which),
            cx,
            move |s, w, cx| change(s, (at + n - 1) % n, true, w, cx),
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
            line = line.child(click(node, ("page-dot", which * 100 + i), cx, move |s, w, cx| change(s, i, i < at, w, cx)));
        }
        line.child(click(
            center().size(px(24.)).child(icon("ChevronRight", 14., color)),
            ("next", which),
            cx,
            move |s, w, cx| change(s, (at + 1) % n, false, w, cx),
        ))
    }
    fn recommendations(&mut self, layout: layout::Recommendation, focused: bool, w: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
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
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let (offset, alpha, hover) = self.daily.slide(id, focused, reduced, w);
        self.request_cover(id, w, cx);
        if !reduced && n > 1 {
            self.request_cover(self.lib.suggestions[(self.suggestion + 1) % n], w, cx);
        }
        let b = &self.lib.books[id];
        let cover = artwork.min(150.);
        let height = cover * 1.5;
        let scale = 1. + 0.035 * hover;
        let angle = if reduced { 0. } else { (1. - hover) * 12f32.to_radians() };
        let (width, tall) = (cover * scale * angle.cos(), height * scale);
        let jacket = self.dashboard_jacket(id, width, tall).absolute()
            .left(px((cover - width) * 0.5)).top(px((height - tall) * 0.5));
        let poster = div().relative().w(px(cover)).h(px(height))
            .child(jacket).child(self.daily.anchor()).child(self.preview.anchor());
        let pic = if self.has_picture(id) {
            click(poster, "rec-book", cx, move |s, w, cx| s.preview_cover(id, cover::Source::Daily, w, cx))
        } else { poster.id("rec-placeholder") }.on_hover(cx.listener(|s, hover: &bool, _, cx| {
            s.daily.cover_hover = *hover;
            cx.notify();
        }));
        let summary = self.lib.summary(id).filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| interface::tr("매일, 읽지 않은 첫 권이나 단독권을 최대 8권 추천합니다.").to_owned());
        let info = col()
            .flex_1()
            .min_w_0()
            .justify_center()
            .child(div().w_full().line_clamp(2).max_h(px(interface::size(18.) * 2.8))
                .font(interface::ui_font(720.)).text_color(rgb(c.ink))
                .text_size(px(interface::size(18.))).line_height(px(interface::size(18.) * 1.4))
                .child(b.title.clone()))
            .child(line(b.credit(), 12., 450., c.muted).mt(px(6.)))
            .child(
                div()
                    .mt(px(9.))
                    .mb(px(6.))
                    .line_clamp(2)
                    .max_h(px(interface::size(12.) * 3.4))
                    .font(interface::ui_font(450.))
                    .text_size(px(interface::size(12.)))
                    .line_height(px(interface::size(12.) * 1.7))
                    .text_color(rgb(c.muted))
                    .child(summary),
            )
            .child(click(
                row().gap(px(6.)).min_h(px(header_hit())).self_start().child(label("읽기", 13., 670., c.accent)).child(icon(
                    "ArrowRight",
                    14.,
                    c.accent,
                )),
                "read-rec",
                cx,
                move |s, w, cx| s.read(id, w, cx),
            ));
        panel = panel.child(row().relative().left(px(offset)).opacity(alpha).flex_1().w_full().gap(px(gap))
            .child(center().w(px(artwork)).flex_none().child(pic)).child(info));
        let mut controls = center().relative().w_full().h(px(24.)).flex_none();
        if n > 1 {
            controls = controls.child(self.pager(1, n, self.suggestion, cx));
            if !reduced {
                controls = controls.child(explain(button(
                    square(if self.autoplay { "Pause" } else { "Play" }, c).absolute().right_0().size(px(25.)),
                    "play", c, cx, |s, w, cx| { s.autoplay = !s.autoplay; s.focus.focus(w, cx); },
                ), if self.autoplay { "일시정지" } else { "자동 넘김" }, c));
            }
        }
        panel.child(controls)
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
            ("소장 도서", "LibraryBig", c.accent, self.lib.registered().len(), None),
            ("최근 추가됨", "Clock3", c.accent, self.lib.added.len(), Some(Route::Added)),
            ("컬렉션", "Layers", c.good, self.lib.collections.len(), Some(Route::Collections)),
            ("읽고 싶은 책", "Bookmark", c.gold, self.lib.wishes(), Some(Route::Want)),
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
            cells = match route {
                Some(route) => cells.child(button(cell, ("count", i), c, cx, move |s, w, cx| s.go(route, w, cx))),
                None => cells.child(cell),
            };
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
            books = books.child(col().w_full().min_h(px(135.)).items_center().justify_center()
                .py(px(22.)).px(px(16.)).gap(px(9.)).border_1().border_color(rgb(c.line))
                .rounded(c.card_radius()).bg(c.surface(c.card))
                .child(icon("BookOpen", 22., c.muted))
                .child(label("다 읽은 책이 이곳에 쌓입니다.", 14., 670., c.ink))
                .child(label("마지막 페이지까지 읽거나 읽기 상태를 완독으로 표시해 보세요.", 12., 500., c.muted)));
        }
        for (pos, id) in ids.into_iter().enumerate() {
            self.request_cover(id, w, cx);
            let b = &self.lib.books[id];
            let cover = self.dashboard_cover(id, cw);
            let hover = div().absolute().top(px(-5.)).left(px(-5.))
                .w(px(cw + 10.)).h(px(cw * 1.5 + 10.))
                .rounded(px(10.)).border_2().border_color(rgb(c.accent))
                .opacity(0.).group_hover("dashboard-book", |e| e.opacity(1.))
                .child(center().absolute().left_0().right_0().bottom(px(15.))
                    .child(center().gap(px(6.)).px(px(12.)).py(px(6.)).rounded_full().bg(rgba(0x121629d9))
                        .child(icon("BookOpen", 16., 0xffffff))
                        .child(label("읽기", 12., 500., 0xffffff))));
            let node = col()
                .group("dashboard-book")
                .relative()
                .flex_none()
                .w(px(cw))
                .child(cover)
                .child(hover)
                .child(line(b.title.clone(), 15., 605., c.ink).mt(px(13.)).line_height(px(interface::size(20.4)))
                    .group_hover("dashboard-book", |e| e.text_color(rgb(c.accent))))
                .child(line(b.credit(), 12.5, 415., c.caption()).mt(px(4.)).line_height(px(interface::size(19.))));
            let hint = jackets::description(b, (index == 0).then(|| Route::Added.date(&self.lib, id)));
            books = books.child(explain(click(node, ("shelf", index * 100 + pos), cx,
                move |s, w, cx| s.read(id, w, cx)), hint, c));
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
