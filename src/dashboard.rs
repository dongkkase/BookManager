use super::*;
use crate::interface::{minute_count, reading_duration as duration};
use chrono::{Datelike, Local, NaiveDate};

mod journal;
mod keepsakes;
mod goal;
const INVALID_GOAL: &str = "0~1,000권, 0~744시간 범위로 입력하세요.";
pub(crate) const GOAL_SAVE_FAILED: &str = "목표를 저장하지 못했습니다. 다시 시도해 주세요.";
mod layout;
mod picks;
mod onboard;
mod empty;
pub(crate) use empty::empty_section;
pub(crate) use onboard::WelcomeArt;
mod continue_reading;
pub(crate) use continue_reading::Journey;
mod jackets;
mod lettering;
mod perspective;
pub(crate) use perspective::JacketCache;

const JACKET_COLORS: [(u32, u32); 6] = [
    (0xd9e6f5, 0x213d66),
    (0xdce9e3, 0x16504c),
    (0xf5e5d4, 0x784229),
    (0x3a4362, 0xfff2dc),
    (0xe7e1ef, 0x523966),
    (0x284b56, 0xf8dbaf),
];

const MINUTES: [usize; 17] = [28, 0, 66, 85, 0, 91, 80, 0, 83, 0, 34, 56, 27, 70, 46, 85, 62];
// Round the two vertical insets together. Rounding each side independently
// shifts the journal when several cards are stacked in a narrow window.
fn insight_card(c: Colors, pad: f32, w: &Window) -> Div {
    let mut edge = 0.;
    let top = snapped_height(&mut edge, pad, w.scale_factor());
    let bottom = snapped_height(&mut edge, pad, w.scale_factor());
    card(c).px(px(pad)).pt(px(top)).pb(px(bottom))
}

fn book_count(count: usize) -> String {
    if interface::current() == 2 { format!("{count}冊") } else { interface::translated!("{}권", count) }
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
            self.calendar_highlights.clear();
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
        cx.on_next_frame(w, |s, w, cx| { s.show_goal_input(false, w, cx); cx.notify(); });
        cx.notify();
    }

    pub fn save_goal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.saving_catalog || !self.editing_goal { return; }
        let goal = match goal::goal_values(&self.goal_inputs[0].read(cx).content, &self.goal_inputs[1].read(cx).content) {
            Ok(goal) => goal,
            Err(index) => {
                self.goal_error = Some(INVALID_GOAL.into());
                self.goal_inputs[index].focus_handle(cx).focus(w, cx);
                self.show_goal_input(false, w, cx);
                cx.notify();
                return;
            }
        };
        self.goal_error = None;
        let submitted = (self.year, self.month);
        let month = format!("{:04}-{:02}", submitted.0, submitted.1);
        let expected = self.lib.activity.goals.get(&month).copied();
        for field in &self.goal_inputs {
            field.update(cx, |input, _| input.set_read_only(true));
        }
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
                for field in &s.goal_inputs {
                    field.update(cx, |input, _| input.set_read_only(false));
                }
                // The month controls and the rest of the workspace remain available during the write.
                let current = (s.year, s.month) == submitted;
                match result {
                    Ok(month) => {
                        if current { s.goals = goal; }
                        s.lib.activity.goals.insert(month.clone(), goal);
                        if s.lib.local && s.lib.shared.is_none() {
                            s.workspace.precise_goals.insert(month, goal);
                            s.workspace.changed = true;
                        }
                        if current && s.editing_goal { s.finish_goal(w, cx); }
                    }
                    Err(error) => {
                        let message = if error.is::<crate::shared::GoalChanged>() {
                            error.to_string()
                        } else {
                            GOAL_SAVE_FAILED.to_owned()
                        };
                        if current && s.editing_goal {
                            s.goal_error = Some(message);
                        } else {
                            s.message(interface::tr(&message), cx);
                        }
                    }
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
            return cover_photo(self.thumbnails.fit(image.clone(), width, height, false), width, height, radius);
        }
        if self.lib.local {
            let (paper, ink) = JACKET_COLORS[b.dashboard_tone()];
            let jacket = col()
                .w(px(width))
                .h(px(height))
                .relative()
                .flex_none()
                .overflow_hidden()
                .rounded(px(radius))
                .bg(rgb(paper))
                .px(px(width * 0.13))
                .py(px(width * 0.14));
            let content = width * 0.74;
            return jacket
                .child(jackets::decoration(radius, mix(paper, ink, 0.16)))
                .child(lettering::cover(b.title.clone(), b.format.clone(), content, ink, None))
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

    pub fn home(&mut self, focus: Option<ElementId>, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.prepare_daily(w,cx);
        if !self.lib.roots.is_empty() && let Some(art) = self.welcome_art.take() { art.release(w, cx); }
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
        let mut cards = layout::Lead::measure(available, interface::scale());
        let (controls, pick) = self.measure_pick(&mut cards, w);
        let (width, gap) = (cards.width, cards.gap);
        let shelf_gap = (available * 0.0187).clamp(16., 31.);
        let section_gap = (available * 0.0255).clamp(20., 40.);
        let row_gap = (available * 0.0245).clamp(24., 35.);
        let latest = !self.lib.activity.latest.is_empty() || !self.lib.local && !self.lib.added.is_empty();
        let title_gap = (available * 0.0165).clamp(14., 24.);
        let path = shell::BarButton::Dashboard("open-folder", 0);
        let over = self.bar_hover.amount(path);
        let folder = center().flex_none().w(px(30.)).h(px(header_hit())).rounded(c.round(7.))
            .bg(rgb(mix(c.bg, c.soft, over))).child(icon("FolderOpen", 16., mix(c.muted, c.accent, over)));
        let heading = if available <= 420. { 23. } else { 28. };
        let top = row().w_full().min_h(px(38.)).flex_wrap().justify_between().gap(px(10.)).mb(px(title_gap)).flex_none()
            .child(lettering::title(heading, c, w))
            .child(row().gap(px(7.))
                .child(title_hint(self.bar_button(click(folder, "open-folder", cx, Desk::focus_location), path, cx), "경로 이동", c))
                .child(self.library_button(false, w, cx)));
        let first = if cards.stacked { col() } else { row() };
        let lead = first
            .gap(px(gap))
            .w_full()
            .flex_none()
            .child(self.journey(&mut cards, w, cx))
            .child(self.recommendations(cards.recommendation, controls, pick, focus == Some("rec-book".into()), w, cx));
        let body = col()
            .w(px(width))
            .flex_none()
            .pt(px((available * 0.02).clamp(16., 30.)))
            .child(top)
            .when(self.lib.local && self.lib.registered().is_empty(), |node|
                node.child(self.registered_empty(width, w, cx).mb(px(gap))))
            .child(lead)
            .child(self.totals(&cards.totals, cards.stacked, cx).mt(px(gap)))
            .when(latest,
                |body| body.child(self.shelf(0, width, shelf_gap, focus.as_ref(), w, cx).mt(px(section_gap))))
            .child(self.keepsakes(width, gap, focus.as_ref(), w, cx).mt(px(if latest { row_gap } else { section_gap })))
            .child(self.shelf(1, width, shelf_gap, focus.as_ref(), w, cx).mt(px(row_gap)));
        // Include the journal's 20px scroll margin in the scroll target without
        // increasing the distance from the preceding shelf.
        let journal = self.journal(width, gap, w, cx).w(px(width)).mt(px(row_gap - 20.)).pt(px(20.)).pb(px(32.))
            .child(row().w_full().items_start().gap(px(8.)).mt(px(26.)).pt(px(16.)).border_t_1().border_color(rgb(c.line))
                .child(icon("FolderOpen", 16., c.muted))
                .child(label("소장 도서와 최신 도서는 현재 등록된 라이브러리를 기준으로 표시합니다.", 11., 450., c.muted)
                    .whitespace_normal().line_height(px(interface::size(11.) * 1.65))));
        let page = col().id("dashboard").size_full().items_center().pr(px(10.)).overflow_y_scroll()
            .child(body).child(journal);
        self.scroll_region(page, &self.home_scroll, 0, cx).h_full()
    }
    fn journey(&mut self, cards: &mut layout::Lead, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let width = cards.journey_width;
        let pad = cards.journey_padding;
        let max = (width - pad * 2.).max(1.);
        let inset = ((self.width - self.left()) * 0.028).clamp(24., 42.);
        let compact = max <= 420.;
        let copy = if compact { max } else { max * 0.67 };
        let count = self.continuations().len();
        let current = self.continuations().get(self.hero).copied();
        let heading = (max * 0.05 * interface::scale()).clamp(interface::size(24.), 40. * interface::scale());
        let title_lines = current.map(|id| {
            let title = &self.lib.books[id].title;
            if c.classic {
                Lettering { size: heading, weight: 780., spacing: -0.035, ink: 0xffffff }
                    .classic_lines(title, px(copy), Some(2), w)
            } else {
                Lettering { size: heading, weight: lettering::heading_weight(780.), spacing: -0.054, ink: 0xffffff }
                    .normal_lines(title, px(copy), Some(2), w)
            }
        }).unwrap_or_default();
        let deck_space = if compact && count > 1 { 40. } else { 0. };
        let link_height = interface::size(24.);
        let action_height = interface::size(34.).max(38.);
        let mut height = cards.journey_height;
        if let Some(id) = current {
            // The text may need two lines even when the recommendation fits on one.
            let progress = if self.lib.books[id].percent > 0 { 30. + interface::size(13.) * 1.5 } else { 0. };
            let needed = inset * 2. + link_height + 12. + heading * 1.26 * title_lines.len() as f32
                + 9. + interface::size(14.) * 1.5 + progress + 19. + action_height + deck_space;
            height = height.max(needed);
            if !cards.stacked { cards.recommendation.height = height; }
        }
        let mut hero = col()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(c.card_radius())
            .overflow_hidden()
            .bg(rgb(0x081535))
            .shadow(shadow(0x10254210, 4., 17.));
        let artwork = current.filter(|_| self.hero > 0).and_then(|id| self.picture_for(id));
        let (background, frame) = self.journey.update(current, artwork, (width, height), w, cx);
        if let (Some(id), Some(image)) = (current, background) {
            let poster = (width * 0.25).min(145.);
            hero = hero
                .child(img(image).absolute().size_full().rounded(c.card_radius()).object_fit(ObjectFit::Cover))
                .when(!compact, |node| node.child(self.dashboard_cover(id, poster).absolute().right(px(width * 0.09))
                    .top(px(height * 0.46 - poster * 0.75)).shadow(shadow(0x00000044, 10., 24.))));
        } else {
            let shade = |part: f32, from: u32, to: u32| div().w(px(width * part)).h_full().bg(linear_gradient(
                90., linear_color_stop(rgba(0x040e3200 | from), 0.), linear_color_stop(rgba(0x040e3200 | to), 1.),
            ));
            hero = hero
                .child(img(self.art.sea.clone()).absolute().size_full().rounded(c.card_radius()).object_fit(ObjectFit::Cover))
                .child(row().absolute().size_full().child(shade(0.37, 199, 145).rounded_l(c.card_radius()))
                    .child(shade(0.23, 145, 102)).child(shade(0.2, 102, 0)));
        }
        let title = click(
            row().gap(px(7.)).h(px(link_height)).flex_none().self_start()
                .child(icon("BookOpen", 17., 0xf2f5ff))
                .child(label("이어서 읽기", 13., 570., 0xf2f5ff))
                .child(icon("ChevronRight", 14., 0xf2f5ff)),
            "reading", cx, |s, w, cx| s.go(Route::Recent, w, cx),
        ).hover(|n| n.underline());
        let title = title_hint(title, "최근 읽은 50개 항목 중 아직 다 읽지 않은 책을 먼저 보여줍니다.", c);
        let Some(id) = current else {
            return hero.child(col().h_full().px(px(pad)).py(px(inset))
                .child(title).child(self.empty_history(max, w)));
        };
        let b = &self.lib.books[id];
        let em = interface::size(13.);
        let bar = (18. * em).min((max * 0.5).max(10. * em)).min(copy);
        let audio = self.lib.path(id).is_some_and(|path| audio::supports(&path));
        let action = match (b.percent, audio) {
            (0, _) => "책 열기",
            (_, true) => "계속 듣기",
            _ => "계속 읽기",
        };
        let resume = shell::BarButton::Dashboard("resume", 0);
        let info = shell::BarButton::Dashboard("continue-info", 0);
        let over = self.bar_hover.amount(info);
        let button = lettering::control(13., 700., 0x111a32);
        let reading = row().gap(px(7.)).h(px(action_height)).flex_none()
            .child(self.bar_button(click(
                center().h_full().px(px(17.)).gap(px(7.)).rounded(c.round(9.))
                    .bg(rgb(mix(0xffffff, 0xe2ebff, self.bar_hover.amount(resume))))
                    .child(icon("BookOpenText", 17., 0x111a32))
                    .child(shaped_caption(button.shape(interface::tr(action), w), leading(button.size, 1.5))),
                "resume", cx, move |s, w, cx| s.read(id, w, cx),
            ), resume, cx))
            .child(title_hint(self.bar_button(click(
                center().size(px(action_height)).flex_none().border_1().border_color(rgba(0xffffff66)).rounded(px(9.))
                    .bg(rgba((mix(0x112140, 0xffffff, over) << 8) | (115. - 64. * over) as u32))
                    .child(icon("Info", 17., 0xffffff)),
                "continue-info", cx, move |s, w, cx| s.resume_details(id, w, cx),
            ), info, cx), "최근 읽은 책 상세 정보", c));
        let author = b.credit();
        let mut text = col().w_full().relative().left(px(8. * (1. - frame))).opacity(0.6 + 0.4 * frame)
            .child(title_hint(lettering::paragraph(title_lines, copy, heading * 1.26)
                .mt(px(12.)).id("continue-title"), b.title.clone(), c))
            .child(title_hint(line(author.clone(), 14., 450., 0xeef2ff).mt(px(9.))
                .line_height(px(interface::size(14.) * 1.5)).id("continue-credit"), author, c));
        if b.percent > 0 {
            let (position, percent) = self.lib.progress_label(id);
            text = text.child(row().mt(px(18.)).w(px(bar)).h(px(interface::size(13.) * 1.5)).gap(px(10.))
                .child(line(position, 13., 450., 0xebefff).flex_1())
                .child(label(format!("{percent}%"), 13., interface::list_weight(690.), 0xebefff).flex_none()))
                .child(percentage(percent, bar, 5., 0xc1bfff, 0xffffff44).mt(px(7.)));
        }
        let intro = col().h_full().justify_center().pl(px(pad)).pb(px(deck_space)).w(px(copy + pad))
            .child(title).child(text).child(reading.mt(px(19.)));
        hero = hero.child(intro);
        if count > 1 {
            hero = hero.child(self.pager(0, count, self.hero, false, w, cx).absolute()
                .bottom(px(if compact { 12. } else { 15. })).right(px(18.))
                .bg(rgba(0x0a142fcb)).rounded(px(20.)).px(px(4.)).py(px(2.)));
        }
        hero
    }
    fn pager(&self, which: usize, n: usize, at: usize, tight: bool, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let light = which == 0;
        let height = header_hit();
        let change = move |s: &mut Desk, index: usize, backwards: bool, cx: &mut Context<Self>| {
            if light {
                s.hero = index;
            } else if !s.daily.loading() {
                s.change_daily(index, backwards, cx);
            }
        };
        let cell = |key: shell::BarButton, width: f32, selected: f32| {
            let t = self.bar_hover.amount(key);
            let (color, bg) = if light {
                (0xffffff, 0xffffff00 | (36. * t) as u32)
            } else {
                (mix(c.muted, c.accent, t.max(selected)), (c.soft << 8) | (255. * t) as u32)
            };
            (center().w(px(width)).h(px(height)).flex_none().rounded(px(7.)).bg(rgba(bg)), color)
        };
        let arrow = |id: &'static str, glyph, index, backwards| {
            let key = shell::BarButton::Dashboard(id, which);
            let (node, color) = cell(key, height, 0.);
            let arrow = node.child(icon(glyph, if light { 16. } else { 15. }, color));
            self.bar_button(click(arrow, (id, which), cx, move |s, _, cx| change(s, index, backwards, cx)), key, cx)
        };
        let line = row().h(px(height)).flex_none()
            .gap(px(if light || tight { 0. } else { 4. }))
            .child(arrow("prev", "ChevronLeft", (at + n - 1) % n, true));
        let mut dots = row();
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        for i in 0..n {
            let id = ("page-dot", which * 100 + i);
            let key = shell::BarButton::Dashboard(id.0, id.1);
            // The mark changes immediately. Only its button changes width and color over time.
            let selected = w.with_global_id(id.into(), |id, w| {
                w.with_element_state(id, |last: Option<style::SelectionHighlight>, w| {
                    let mut highlight = last.unwrap_or_default();
                    highlight.update(i == at, reduced, w);
                    (highlight.amount, highlight)
                })
            });
            let width = if tight { 12. } else { 15. + 9. * selected };
            let (node, color) = cell(key, width, selected);
            let node = node.child(dot(6., color).flex_none()
                .when(at == i, |d| d.w(px(17.))).when(at != i, |d| d.opacity(0.5)));
            let button = self.bar_button(click(node, id, cx, move |s, _, cx| change(s, i, i < at, cx)), key, cx);
            dots = dots.child(if light {
                title_hint(button, self.lib.books[self.continuations()[i]].title.clone(), c)
            } else { button });
        }
        line.child(dots).child(arrow("next", "ChevronRight", (at + 1) % n, false))
    }
    fn recommendations(&mut self, layout: layout::Recommendation, heading: picks::Heading,
        pick: Option<picks::Pick>, focused: bool, w: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let n = self.lib.suggestions.len();
        let layout::Recommendation {width, height, pad, top, artwork, gap} = layout;
        let tight = width - pad * 2. - 2. <= 285.;
        let settings = shell::BarButton::Dashboard("rec-settings", 0);
        let t = self.bar_hover.amount(settings);
        let preferences = center().size(px(header_hit())).rounded(px(7.)).flex_none()
            .bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(icon("SlidersHorizontal", 16., mix(c.muted, c.accent, t)));
        let title = row().w_full().gap(px(4.)).flex_wrap().flex_none().min_h(px(header_hit()))
            .when(tight, |n| n.gap_x(px(3.)).gap_y(px(6.)))
            .child(row().gap(px(7.)).mr_auto().max_w_full().flex_none()
                .child(icon("Sparkles", 17., c.accent))
                .child(heading.caption))
            .child(title_hint(self.bar_button(click(preferences, "rec-settings", cx,
                |s, w, cx| s.open_preferences(w, cx)), settings, cx), "추천 취향 조절", c))
            .when(pick.is_some(), |node| {
                let key = shell::BarButton::Dashboard("shuffle", 0);
                let fill = mix(c.tint, mix(c.card, c.accent, 0.18), self.bar_hover.amount(key));
                let shuffle = center().flex_none().gap(px(5.)).min_h(px(header_hit())).px(px(9.)).rounded(px(7.))
                    .bg(rgb(fill)).child(icon("Shuffle", 14., c.accent))
                    .child(heading.shuffle);
                // Keep the original focus handle while the picker closes. shuffle_daily
                // ignores activation until the current request has finished.
                let shuffle = shuffle.when(self.daily.loading(), |n| n.opacity(0.5));
                node.child(self.bar_button(click(shuffle, "shuffle", cx, Self::shuffle_daily), key, cx))
            });
        let mut panel = card(c).id("today-recommendation").track_focus(&self.daily.focus)
            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|s,hover:&bool,_,_|s.daily.hover(*hover)))
            .when(self.daily.focus.is_focused(w),|d|d.border_color(rgb(c.accent)))
            .w(px(width))
            .h(px(height))
            .px(px(pad))
            .pt(px(top))
            .pb(px(12.))
            .bg(linear_gradient(138., linear_color_stop(rgb(c.card), 0.25), linear_color_stop(rgb(mix(c.card,c.accent,0.04)), 1.)))
            .child(title);
        let Some(picks::Pick { id, title, description }) = pick else {
            self.daily.jacket.clear(w, cx);
            return panel.child(self.empty_picks(gap));
        };
        let reduced = cx.global::<settings::Motion>().reduced(cx);
        let (offset, alpha, hover) = self.daily.slide(id, focused, reduced, w);
        self.request_cover(id, w, cx);
        if !reduced && n > 1 {
            self.request_cover(self.lib.suggestions[(self.suggestion + 1) % n], w, cx);
        }
        let cover = artwork.min(150.);
        let height = cover * 1.5;
        let jacket = self.recommendation_jacket(id, cover, hover, reduced, w, cx);
        let b = &self.lib.books[id];
        let poster = div().relative().w(px(cover)).h(px(height))
            .child(jacket).child(self.daily.anchor()).child(self.preview.anchor());
        let author = b.credit();
        let info = col().flex_1().min_w_0().justify_center()
            .child(title_hint(title.id("rec-title"), b.title.clone(), c))
            .child(title_hint(line(author.clone(), 12., 450., c.muted).mt(px(6.))
                .line_height(px(interface::size(12.) * 1.5)).id("rec-credit"), author, c))
            .child(description.mt(px(9.)))
            .child(click(
                row().gap(px(7.)).mt(px(6.)).min_h(px(header_hit())).self_start().child(label("읽기", 13., 670., c.accent)).child(icon(
                    "ArrowRight",
                    14.,
                    c.accent,
                )),
                "read-rec",
                cx,
                move |s, w, cx| s.read(id, w, cx),
            ).hover(|n| n.underline()));
        // The text column precedes the jacket in the tab sequence.
        let pic = if self.has_picture(id) {
            click(poster, "rec-book", cx, move |s, w, cx| s.preview_cover(id, cover::Source::Daily, w, cx))
        } else { poster.id("rec-placeholder") }.hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent).on_hover(cx.listener(|s, hover: &bool, _, cx| {
            s.daily.cover_hover = *hover;
            cx.notify();
        }));
        panel = panel.gap(px(12.)).child(row().flex_row_reverse().relative().left(px(offset)).opacity(alpha).flex_1().w_full().gap(px(gap))
            .child(info).child(center().w(px(artwork)).flex_none().child(pic)));
        let mut controls = center().relative().w_full().h(px(header_hit() - 6.)).flex_none();
        if n > 1 {
            controls = controls.child(self.pager(1, n, self.suggestion, tight, w, cx));
            if !reduced {
                let key = shell::BarButton::Dashboard("play", 0);
                let t = self.bar_hover.amount(key);
                let playback = center().size(px(header_hit())).flex_none().rounded(px(7.))
                    .when(!tight, |n| n.absolute().right_0().top(px(-3.)))
                    .when(tight, |n| n.ml(px(5.)))
                    .bg(rgba((c.soft << 8) | (t * 255.) as u32))
                    .child(icon(if self.autoplay { "Pause" } else { "Play" }, 15., mix(c.muted, c.accent, t)));
                controls = controls.child(self.bar_button(click(playback, "play", cx,
                    |s, _, _| { if !s.daily.loading() { s.autoplay = !s.autoplay; } }), key, cx));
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
                    .child(line(number(value), size.value, interface::list_weight(690.), c.ink)
                        .line_height(px(interface::size(size.value) * 1.3))))
                .when(i > 0, |e| e.child(icon("ChevronRight", 14., c.muted)));
            cells = match route {
                Some(route) => {
                    let key = shell::BarButton::Dashboard("count", i);
                    let fill = mix(c.card, c.soft, self.bar_hover.amount(key));
                    cells.child(self.bar_button(click(cell.bg(rgb(fill)), ("count", i), cx,
                        move |s, w, cx| s.go(route, w, cx)), key, cx))
                }
                None => cells.child(cell),
            };
        }
        strip.child(cells)
    }
}

impl Desk {
    fn section_link(&self, key: shell::BarButton, title: &'static str) -> Div {
        let c = self.c;
        let t = self.bar_hover.amount(key);
        let color = mix(c.muted, c.accent, t);
        row().gap(px(4.)).rounded(c.round(7.)).h(px(header_hit())).px(px(7.)).flex_none()
            .bg(rgba((c.soft << 8) | (t * 255.) as u32))
            .child(label(title, 13., 480., color))
            .child(icon("ChevronRight", 13., color))
    }

    fn shelf(&mut self, index: usize, width: f32, gap: f32, focus: Option<&ElementId>, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = self.c;
        let (title, route, list) = if index == 0 {
            ("최근 추가됨", Route::Added, if self.lib.local { &self.lib.activity.latest } else { &self.lib.added })
        } else {
            ("완독한 책", Route::Finished, &self.lib.finished)
        };
        let count = layout::columns(width, interface::size(13.));
        let cw = (width - gap * (count - 1) as f32) / count as f32;
        let (ids, actions) = layout::shelf(list, self.shelves[index], count);
        let description = if index == 0 {
            interface::tr("파일 생성일이 최신인 순서입니다. 생성일이 없으면 수정일을 사용합니다.").to_owned()
        } else {
            book_count(list.len())
        };
        let mut heading = row().w_full().min_h(px(header_hit())).flex_none().flex_wrap().gap(px(10.)).justify_between()
            .child(title_hint(lettering::section(title, c, w).id(("shelf-title", index)), description, c));
        let mut controls = row().gap(px(1.)).ml_auto();
        if let Some(targets) = actions {
            for (side, name) in ["ChevronLeft", "ChevronRight"].into_iter().enumerate() {
                let at = targets[side];
                let id = ("shelf-move", index * 2 + side);
                let key = shell::BarButton::Dashboard(id.0, id.1);
                let t = self.bar_hover.amount(key);
                let node = center().size(px(header_hit())).rounded(px(7.))
                    .bg(rgba((c.soft << 8) | (t * 255.) as u32))
                    .child(icon(name, 16., mix(c.muted, c.accent, t)));
                controls = controls.child(self.bar_button(click(node, id, cx, move |s, _, _| s.shelves[index] = at), key, cx));
            }
        }
        let key = shell::BarButton::Dashboard("shelf-link", index);
        let link = self.section_link(key, "전체 보기").pr_0().gap(px(2.)).when(actions.is_some(), |n|
            n.relative().ml(px(10.)).pl(px(14.)).child(rule(c.line, header_hit() - 16.).absolute().left_0().top(px(8.))));
        heading = heading.child(controls.child(self.bar_button(click(link,
            ("shelf-link", index), cx, move |s, w, cx| s.go(route, w, cx)), key, cx)));
        let mut books = row().items_start().gap(px(gap)).w_full().flex_none().mt(px(16.));
        if ids.is_empty() {
            books = books.child(empty_section("BookOpen", 16., "다 읽은 책이 이곳에 쌓입니다.",
                "마지막 페이지까지 읽거나 읽기 상태를 완독으로 표시해 보세요.", c));
        }
        for (pos, id) in ids.into_iter().enumerate() {
            self.request_cover(id, w, cx);
            let b = &self.lib.books[id];
            let cover = self.dashboard_cover(id, cw);
            let key = ("shelf", index * 100 + pos);
            let focused = focus == Some(&key.into());
            let hover = div().absolute().top(px(-5.)).left(px(-5.))
                .w(px(cw + 10.)).h(px(cw * 1.5 + 10.))
                .rounded(px(10.)).border_2().border_color(rgb(c.accent))
                .when(!focused, |n| n.opacity(0.)).group_hover("dashboard-book", |e| e.opacity(1.))
                .child(center().absolute().left_0().right_0().bottom(px(15.))
                    .child(center().gap(px(6.)).px(px(12.)).py(px(6.)).rounded_full().bg(rgba(0x121629d9))
                        .child(icon("BookOpen", 16., 0xffffff))
                        .child(label("읽기", 12., 450., 0xffffff).line_height(px(interface::size(18.))))));
            let node = col()
                .group("dashboard-book")
                .relative()
                .flex_none()
                .w(px(cw))
                .child(cover)
                .child(hover)
                .child(line(b.title.clone(), 15., interface::list_weight(605.), if focused { c.accent } else { c.ink }).mt(px(13.)).line_height(px(interface::size(20.4)))
                    .group_hover("dashboard-book", |e| e.text_color(rgb(c.accent))))
                .child(line(b.credit(), 12.5, 415., c.caption()).mt(px(4.)).line_height(px(interface::size(19.))));
            let hint = jackets::description(b, (index == 0).then(|| Route::Added.date(&self.lib, id)));
            books = books.child(title_hint(click(node, key, cx,
                move |s, w, cx| s.read(id, w, cx)), hint, c));
        }
        col().flex_none().w_full().child(heading).child(books)
    }
}
