//! The selected file's metadata is already available in the shelf index and
//! the asynchronous inspector. Rendering a panel must never reopen the file.
use super::*;
use crate::shell::BarButton;

mod directory;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Book, Comic, Pdf, Audio }

type FieldRow = (&'static str, &'static str, String);

struct Media {
    kind: Kind,
    title: String,
    series: String,
    byline: String,
    tags: Vec<String>,
    rows: Vec<FieldRow>,
    extras: Vec<FieldRow>,
}

fn fallback(primary: &str, alternate: &str) -> String {
    if primary.trim().is_empty() { alternate } else { primary }.trim().to_owned()
}

fn fields_joined(values: &[&str]) -> String {
    authors::names(&values.join(", ")).into_iter().map(|(_, name)| name).collect::<Vec<_>>().join(", ")
}

fn reading_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0. { return "-".into(); }
    let minutes = (seconds / 60.).ceil() as usize;
    if minutes >= 60 {
        interface::translated!("{}시간 {}분", number(minutes / 60), minutes % 60)
    } else { interface::translated!("{}분", minutes) }
}

fn audio_rate(value: &str, sample: bool) -> String {
    let Ok(value) = value.trim().parse::<f64>() else { return String::new(); };
    if !value.is_finite() || value <= 0. { return String::new(); }
    let kilo = if value >= 1000. { value / 1000. } else { value };
    if sample { format!("{} kHz", (kilo * 100.).round() / 100.) } else { format!("{} kbps", kilo.round()) }
}

fn detail_size(size: u64) -> String {
    if size == 0 { return "-".into(); }
    if size < 1024 { return format!("{size} B"); }
    let mut amount = size as f64;
    let mut suffix = "B";
    for unit in ["KB", "MB", "GB", "TB"] {
        if amount < 1024. { break; }
        amount /= 1024.;
        suffix = unit;
    }
    format!("{amount:.2} {suffix}")
}

fn publication_date(date: &str) -> String {
    let mut parts = date.trim().split(['-', '/', '.']);
    let year = parts.next().unwrap_or_default();
    if year.len() != 4 || !year.bytes().all(|c| c.is_ascii_digit()) { return date.to_owned(); }
    let mut formatted = year.to_owned();
    for part in parts.take(2) {
        let digits = part.trim().bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=2).contains(&digits) { break; }
        formatted.push('-');
        if digits == 1 { formatted.push('0'); }
        formatted.push_str(&part.trim()[..digits]);
    }
    formatted
}

impl Media {
    fn read(desk: &Desk, id: usize) -> Self {
        let b = &desk.lib.books[id];
        let get = |key: &str| desk.inspector.get(Entry::Book(id), key);
        let value = |key, field| desk.item_value(id, key, field);
        let kind = match b.format.as_ref() {
            "CBZ" | "ZIP" | "CB7" | "7Z" | "RAR" | "CBR" => Kind::Comic,
            "PDF" => Kind::Pdf,
            format if inspect::audio_format(&format.to_ascii_lowercase()) => Kind::Audio,
            _ => Kind::Book,
        };
        let title = fallback(get("title"), &b.title);
        let mut series = value("series", Field::Series);
        if series.is_empty() && matches!(kind, Kind::Book | Kind::Comic) && !get("title").is_empty() {
            series = b.title.clone();
        }
        let artist = fallback(&b.author, get("writer"));
        let mut byline = artist.clone();
        let publisher = fallback(&b.publisher, get("publisher"));
        let published = publication_date(&value("publish_date", Field::Published));
        let summary = desk.lib.summary(id).filter(|s| !s.is_empty()).unwrap_or_else(|| get("summary").to_owned());
        let tags = fields_joined(&[&fallback(&b.genre, get("genre")), &value("tags", Field::Tags)])
            .split(", ").filter(|s| !s.is_empty()).map(str::to_owned).collect();
        let pages = if b.pages > 0 { b.pages } else { get("page_count").parse().unwrap_or_default() };
        let seconds = if kind == Kind::Audio {
            value("duration_seconds", Field::Duration).parse::<f64>().unwrap_or_default()
        } else { f64::from(pages) * 20. };
        let rating = ("SupportStar", "평점", b.rating_label());
        let estimate = ("DetailClock", "예상 독서 시간", reading_time(seconds));
        let company = ("DetailBuilding", "출판사", publisher);
        let mut extras = Vec::new();
        let rows = match kind {
            Kind::Book | Kind::Pdf => {
                let mut rows = Vec::new();
                if kind == Kind::Book {
                    byline = fields_joined(&[&artist, &value("creators", Field::Creators), get("producer")]);
                    let volume = fallback(desk.lib.volume(id), &fallback(get("volume"), get("number")));
                    rows.push(("ContextFileLines", "시리즈번호", volume));
                    extras.push(("ContextFileLines", "책설명", summary));
                } else {
                    series.clear();
                    extras.push(("ContextFileLines", "주제/설명", fallback(get("subject"), &summary)));
                }
                rows.extend([
                    ("DetailUser", "작가", byline.clone()),
                    company,
                    ("DetailCalendarDays", "발행일", published),
                    ("DetailTag", "ISBN", fallback(&value("isbn", Field::Isbn), get("identifier"))),
                    ("ReaderLanguage", "언어 코드 (ISO)", value("language", Field::Language)),
                    rating,
                    estimate,
                ]);
                if kind == Kind::Pdf {
                    rows.extend([
                        ("ContextFileSignature", "PDF 버전", get("pdf_version").into()),
                        ("DetailCube", "생성 도구", get("creator").into()),
                        ("ReaderGear", "PDF 생성기", get("producer").into()),
                        ("DetailCheck", "트래핑", get("trapped").into()),
                    ]);
                }
                rows
            }
            Kind::Comic => {
                let creators = fields_joined(&[
                    &value("creators", Field::Creators), &artist, &value("penciller", Field::Penciller),
                    &value("inker", Field::Inker), &value("colorist", Field::Colorist),
                    &value("letterer", Field::Letterer), &value("cover_artist", Field::CoverArtist),
                ]);
                byline = fallback(&artist, &creators);
                extras.extend([
                    ("ContextFileLines", "줄거리", fallback(&summary, interface::tr("줄거리 정보가 없습니다."))),
                    ("DetailUsers", "등장인물", value("characters", Field::Characters)),
                ]);
                let labels = [value("format", Field::Format), get("manga").to_owned()];
                vec![
                    ("DetailUser", "제작진", creators),
                    company,
                    ("ContextFileLines", "페이지수", if pages > 0 { number(pages as usize) } else { String::new() }),
                    estimate,
                    ("ReaderBookOpen", "전체권수", value("volume_count", Field::VolumeCount)),
                    ("DetailBoxArchive", "포맷 / 망가(방향)", labels.into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" / ")),
                    rating,
                    ("DetailChild", "연령등급", value("age_rating", Field::AgeRating)),
                    ("DetailCalendarDays", "출간일", published),
                    ("DetailLink", "링크", get("web").into()),
                ]
            }
            Kind::Audio => {
                let album = value("album", Field::Album);
                series = fallback(&series, &album);
                let track = |key, total| {
                    let n = get(key);
                    let total = get(total);
                    if n.is_empty() || total.is_empty() { n.to_owned() } else { format!("{n} / {total}") }
                };
                let duration = if seconds.is_finite() && seconds > 0. { audio::clock(seconds.round()) } else { String::new() };
                extras.extend([
                    ("DetailClock", "재생 시간", duration),
                    ("SupportTowerBroadcast", "비트레이트", audio_rate(get("bitrate"), false)),
                    ("SupportTowerBroadcast", "샘플레이트", audio_rate(get("sample_rate"), true)),
                    ("DetailFile", "코덱", value("codec", Field::Codec)),
                    ("DetailBoxArchive", "포맷/컨테이너", fallback(get("container"), get("format"))),
                    ("DetailUsers", "채널", get("channels").into()),
                    ("ContextFileLines", "MIME 형식", get("mime_type").into()),
                    ("ReaderBookOpen", "책설명", summary),
                ]);
                vec![
                    rating, estimate,
                    ("DetailUser", "아티스트", artist),
                    ("DetailBook", "앨범", album),
                    ("DetailUsers", "앨범 아티스트", get("album_artist").into()),
                    ("DetailUser", "작곡가", get("composer").into()),
                    company,
                    ("DetailCalendarDays", "연도", published.split('-').next().unwrap_or_default().to_owned()),
                    ("DetailList", "트랙", track("track_number", "track_total")),
                    ("ContextFileLines", "디스크", track("disc_number", "disc_total")),
                ]
            }
        };
        if series == title { series.clear(); }
        Self { kind, title, series, byline, tags, rows, extras }
    }
}

#[derive(Clone, Copy)]
struct Panel<'a, 'b> {
    desk: &'a Desk,
    id: usize,
    entry: Entry,
    side: bool,
    cx: &'a Context<'b, Desk>,
}

fn wrapped(points: f32, weight: f32, ink: u32) -> Div {
    let font = interface::size(points);
    div().min_w_0().font(interface::ui_font(weight)).text_size(px(font))
        .line_height(px((font * 1.44).round())).text_color(rgb(ink))
}

impl Panel<'_, '_> {
    fn text(self, node: Div, index: usize, text: String) -> Div {
        if keyboard::is_passive() { return node.child(text); }
        self.desk.selectable(node, Passage::Detail(self.entry), index, text, self.cx)
    }

    fn hover(self, node: Stateful<Div>, key: BarButton) -> Stateful<Div> {
        if keyboard::is_passive() { return node; }
        self.desk.bar_button(node, key, self.cx)
    }

    fn authors(self, byline: &str, heading: bool) -> Div {
        let c = self.desk.c;
        let key = if heading { "detail-byline" } else { "detail-writer" };
        let mut names = row().flex_wrap().min_w_0().when(self.side && heading, |n| n.justify_center());
        for (i, (_, name)) in authors::names(byline).into_iter().enumerate() {
            if i > 0 { names = names.child(label(", ", 12., 530., c.ink)); }
            if name == "-" {
                names = names.child(label("-", 12., 530., c.ink));
                continue;
            }
            let tip = interface::translated!("저자에서 {} 검색", name);
            let button = click(wrapped(12., 570., c.accent).child(name.clone()), (key, i), self.cx, move |s,w,cx| {
                s.go(Route::Authors, w, cx);
                s.apply_search(name.clone(), w, cx);
            }).hover(|n| n.underline());
            names = names.child(explain(button, tip, c));
        }
        names
    }

    fn heading(self, media: &Media) -> Div {
        let c = self.desk.c;
        let id = self.id;
        let mut head = col().w_full().flex_none().when(self.side, |n| n.items_center().text_center());
        if !media.series.is_empty() {
            head = head.child(self.text(wrapped(11., 500., c.muted).mb(px(3.)), 0, media.series.clone()));
        }
        let size = if self.side { 20. } else { 18. };
        let title = click(wrapped(size, 740., c.ink).line_height(px(interface::size(size) * 1.32))
            .child(media.title.clone()), "detail-info", self.cx, move |s,w,cx| s.pop(Menu::Book(id), w, cx))
            .hover(move |n| n.text_color(rgb(c.accent)));
        let mut byline = row().w_full().mt(px(6.)).gap(px(7.)).flex_wrap()
            .when(self.side, |n| n.justify_center());
        if !media.byline.is_empty() { byline = byline.child(self.authors(&media.byline, true)); }
        byline = byline.child(label(self.desk.lib.books[id].format.to_string(), 10., 600., c.accent)
            .px(px(5.)).py(px(2.)).rounded(px(4.)).bg(rgb(c.tint)));
        for tag in &media.tags {
            byline = byline.child(wrapped(10., 530., c.muted).px(px(5.)).py(px(2.))
                .rounded(px(4.)).bg(rgb(c.hover)).child(tag.clone()));
        }
        head.child(explain(title, "도서 정보", c)).child(byline)
    }

    fn preview_button(self, pic: Div, id: usize) -> AnyElement {
        let desk = self.desk;
        let key = BarButton::Browse("detail-pic", id);
        let hover = desk.bar_hover.amount(key);
        let accent = desk.c.accent;
        let handle = desk.preview.trigger.get_or_init(|| self.cx.focus_handle().tab_stop(true));
        let trigger = handle.clone();
        let zoom = center().absolute().bottom(px(8.)).right(px(7.)).size(px(24.))
            .child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                let t = if trigger.is_focused(w) && w.last_input_was_keyboard() { 1. } else { hover };
                let alpha = (153. + t * 102.).round() as u32;
                let fill_color = rgba((mix(0x101627, accent, t) << 8) | alpha);
                w.paint_quad(fill(bounds, fill_color).corner_radii(px(6.)));
            }).absolute().inset_0())
            .child(icon("ZoomIn", 16., 0xffffff));
        let pic = pic.shadow(shadow(0x0d153931, 6., 14.))
            .when(!keyboard::is_passive(), |n| n.child(desk.preview.anchor())).child(zoom);
        self.hover(keyboard::click_with_focus(pic, "detail-pic".into(), Some(handle), self.cx,
            move |s, w, cx| s.preview_cover(id, cover::Source::Shelf, w, cx)), key).into_any_element()
    }

    fn poster(self, width: f32, audio: bool) -> AnyElement {
        let id = self.id;
        let height = if audio { width } else { 1.5 * width };
        let pic = self.desk.picture(Entry::Book(id), width, height, false, false);
        if !self.desk.has_picture(id) { return pic.into_any_element(); }
        self.preview_button(pic, id)
    }

    fn actions(self, audio: bool) -> Div {
        let id = self.id;
        let c = self.desk.c;
        let open = BarButton::Browse("detail-open", id);
        let more = BarButton::Browse("detail-more", id);
        let h = px(interface::row_height(32.));
        let fill = mix(c.accent, c.ink, self.desk.bar_hover.amount(open) * 0.17);
        let expanded = self.desk.menu == Menu::DetailActions(id);
        let extra = if expanded { c.card } else { mix(c.card, c.hover, self.desk.bar_hover.amount(more)) };
        let entry = self.entry;
        let gap = self.desk.gap(entry).is_some();
        let start = center().flex_1().min_w_0().h(h).gap(px(6.)).rounded(px(4.)).bg(rgb(fill))
            .child(icon(if gap { "ContextFolderOpen" } else if audio { "DetailHeadphones" } else { "ReaderBookOpen" }, 18., c.button))
            .child(label(if gap { "폴더 열기" } else if audio { "듣기" } else { "읽기" }, 12., 650., c.button));
        let start = click(start, "detail-open", self.cx, move |s,w,cx| s.show_entry(entry, w, cx))
            .active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.29))));
        let menu = click(center().flex_none().size(h).rounded(px(4.)).bg(rgb(extra))
            .child(icon("SidebarMore", 16., c.ink)), "detail-more", self.cx,
            move |s,w,cx| s.pop(Menu::DetailActions(id), w, cx)).active(move |n| n.bg(rgb(c.tint)));
        row().w_full().gap(px(6.)).flex_none().child(self.hover(start, open))
            .child(explain(self.hover(menu, more), "더보기", c))
    }

    fn captions(self) -> Div {
        let b = &self.desk.lib.books[self.id];
        let stamp = |key, seconds| {
            let value = self.desk.inspector.get(Entry::Book(self.id), key);
            if !value.is_empty() { value.to_owned() }
            else if seconds > 0 { format_date(seconds, true) } else { "-".into() }
        };
        let mut captions = col().w_full().flex_none().when(self.side, |n| n.text_center().items_center());
        for (i, caption) in [format!("{} ({})", b.name(), detail_size(b.size)),
            stamp("created", b.created), stamp("modified", b.modified)].into_iter().enumerate() {
            captions = captions.child(self.text(wrapped(10., 500., self.desk.c.muted)
                .when(self.side, |n| n.line_height(px(interface::size(16.)))), 128 + i, caption));
        }
        captions
    }

    fn field(self, field: &FieldRow, i: usize, label_width: f32, two: bool) -> Div {
        let (symbol, name, value) = field;
        let c = self.desk.c;
        let id = self.id;
        let label = self.text(wrapped(12., 500., c.muted).flex_1(), i * 2 + 4, interface::tr(name).to_owned());
        let title = row().w(px(label_width)).flex_none().gap(px(7.))
            .child(icon(symbol, 12., c.muted)).child(label);
        let mut data = row().flex_1().min_w_0().gap(px(5.))
            .when(!two, |n| n.pl(px(10.))).when(two, |n| n.pr(px(12.)));
        if matches!(*name, "작가" | "제작진" | "아티스트") {
            data = data.child(self.authors(value, false));
        } else if *name == "링크" && let Some(link) = inspect::external_link(value) {
            data = data.child(click(wrapped(12., 570., c.accent).child(value.clone()), "detail-web",
                self.cx, move |_,_,cx| cx.open_url(&link)).hover(|n| n.underline()));
        } else {
            data = data.child(self.text(wrapped(12., 570., c.ink).flex_1(), i * 2 + 5, fallback(value, "-")));
        }
        if *name == "평점" && self.desk.lib.path(id).is_some() {
            let key = BarButton::Browse("detail-rating", id);
            let a = self.desk.bar_hover.amount(key);
            let edit = center().flex_none().border_1().rounded(px(4.))
                .border_color(rgb(mix(c.line, c.accent, a))).bg(rgba((c.tint << 8) | (a * 255.) as u32))
                .h(px(interface::row_height(24.))).px(px(8.)).child(crate::style::label("수정", 11., 560., c.accent));
            let edit = click(edit, "detail-rating", self.cx, move |s,w,cx| s.rate_book(id, w, cx));
            data = data.child(explain(self.hover(edit, key), "평점 수정", c));
        }
        row().flex_1().gap(px(if two { 8. } else { 0. })).child(title).child(data)
    }

    fn grid(self, fields: &[FieldRow], width: f32, two: bool) -> Div {
        let c = self.desk.c;
        let inset = if self.side { 0. } else if two { 18. } else { 12. };
        let space = width - inset * 2.;
        let label_width = if two { (space * 0.15).max(86.) } else if self.side { 100. } else { (space * 0.3).max(78.) };
        let columns = if two { 2 } else { 1 };
        let mut grid = col().px(px(inset)).py(px(if self.side { 10. } else { 7. }))
            .when_else(self.side, |n| n.w_full().flex_none(), |n| n.flex_1());
        let count = fields.len();
        for (i, fields) in fields.chunks(columns).enumerate() {
            let mut line = row().w_full().flex_none().min_h(px(interface::row_height(28.)))
                .gap(px(8.)).when((i + 1) * columns < count, |n| {
                    n.border_b_1().border_color(rgba((c.line << 8) | 0x99))
                });
            for (j, field) in fields.iter().enumerate() {
                line = line.child(self.field(field, i * columns + j, label_width, two));
            }
            if fields.len() < columns { line = line.child(grow()); }
            grid = grid.child(line);
        }
        grid
    }

    fn info(self, media: &Media, width: f32, two: bool) -> Div {
        let c = self.desk.c;
        let grid = self.grid(&media.rows, if self.side { width } else { (width - 1.) * 0.5 }, two);
        let mut extra = col().gap(px(12.)).py(px(16.)).border_color(rgb(c.line))
            .when_else(self.side, |n| n.flex_none().w_full().border_t_1(), |n| n.flex_1().px(px(17.)).border_l_1());
        for (i, (symbol, name, text)) in media.extras.iter().enumerate() {
            let inline = media.kind == Kind::Audio && *name != "책설명";
            let mut group = if inline { row().flex_wrap().gap(px(7.)) } else { col().gap(px(4.)) };
            group = group.w_full().flex_none().child(row().gap(px(7.)).child(icon(symbol, 12., c.gold))
                .child(self.text(wrapped(11., 650., c.gold), 64 + i * 2, interface::tr(name).to_owned())))
                .child(self.text(wrapped(12., 510., c.muted), 65 + i * 2, fallback(text, "-")));
            extra = extra.child(group);
        }
        let card = if self.side {
            col().flex_none().w_full().border_y_1()
        } else {
            div().flex().flex_row().min_w_0().w(px(width)).border_l_1().flex_none()
        };
        card.border_color(rgb(c.line)).child(grid).child(extra)
    }
}

impl Desk {
    pub(super) fn short_media_panel(&self, id: usize) -> bool {
        let b = &self.lib.books[id];
        matches!(b.format.as_ref(), "EPUB" | "TXT" | "TEXT" | "MD" | "HTML")
            && self.lib.field(id, Field::Series).is_empty()
            && self.inspector.get(Entry::Book(id), "series").is_empty()
            && matches!(self.inspector.get(Entry::Book(id), "title"), title if title.is_empty() || title == b.title)
    }

    pub(super) fn media_panel(&self, entry: Entry, size: f32, side: bool, scroll: &ScrollHandle, cx: &Context<Self>) -> Div {
        let id = match entry {
            Entry::Folder(id) => id,
            _ => match entry.book(&self.lib) { Some(id) => id, None => return div() },
        };
        let panel = Panel { desk: self, id, entry, side, cx };
        let pad = if side { (self.width * 0.0135).clamp(16., 25.) } else { f32::from(self.browse_padding()) };
        let gutter = if side || size <= 184. || scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let width = if side { size } else { self.grid.width };
        let inner = (width - pad * 2. - if side { 0. } else { gutter }).max(1.);
        let poster_width = if side { (self.height * 0.15).clamp(108., 166.).min(inner) }
            else { (self.height * 0.095).clamp(73., 97.) };
        let mut footer = None;
        let sections = if matches!(entry, Entry::Folder(_)) {
            panel.directory(inner, poster_width, width)
        } else {
            panel.document(inner, poster_width, width, pad, &mut footer)
        };
        let mut content = col().id("item-details").w_full().h_full().pl(px(pad))
            .pr(px(pad + if side { 0. } else { gutter })).when_else(keyboard::is_passive(), |n| n.overflow_hidden().relative().top(scroll.offset().y),
                |n| n.overflow_y_scroll().track_scroll(scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(sections.flex_none());
        if let Entry::Book(_) = entry && let Some(&count) = self.lib.duplicate_counts.get(&id).filter(|&&n| n > 0) {
            content = content.child(panel.duplicate_details(count));
        }
        let visible = if side { f32::from(scroll.bounds().size.height) } else { size };
        col().size_full().child(col().relative().w_full().flex_1().overflow_hidden().child(content)
            .when(!keyboard::is_passive(), |n| n.child(self.scroll_thumb(scroll, visible, 8, cx))))
            .children(footer)
    }
}

impl Panel<'_, '_> {
    fn duplicate_details(self, count: usize) -> Div {
        let c = self.desk.c;
        let heading = interface::translated!("중복 파일 검사 완료 (중복 {}건 발견)", count);
        let mut list = col().w_full().flex_none().mt(px(10.)).mb(px(16.)).py(px(10.)).px(px(14.))
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).rounded(px(6.))
            .child(self.text(wrapped(11., 700., c.gold).mb(px(8.)), 128, heading));
        for (index, (path, bytes, score)) in self.desk.tracking.matches(self.id).enumerate() {
            let first = 129 + index * 4;
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let ratio = format!("{}%", duplicates::percentage(score));
            let size = if bytes == 0 { "0 B".to_owned() } else { detail_size(bytes) };
            let meta = col().min_w_0().gap(px(2.)).when_else(self.side, |n| n.flex_1(), |n| n.w(px(180.)).flex_none())
                .child(self.text(wrapped(11., 700., c.ink), first + 1, name))
                .child(self.text(wrapped(11., 500., c.muted), first + 2, size)
                    .id(("dup-size", index)).tooltip(move |_, cx| explanation(format!("{} B", number(bytes as usize)), c, cx)));
            let head = div().flex().flex_row().min_w_0().gap(px(8.))
                .child(self.text(wrapped(11., 500., c.ink).w(px(if self.side { 40. } else { 58. })).flex_none(), first, ratio))
                .child(meta);
            let path = self.text(wrapped(11., 500., c.accent).line_height(px(interface::size(13.)))
                .font_family(if cfg!(target_os = "macos") { "Menlo" } else { "Consolas" }),
                first + 3, path.to_string_lossy().into_owned());
            let item = if self.side { col().gap(px(8.)).child(head).child(path) }
                else { head.child(path.flex_1()) };
            list = list.child(item.w_full().flex_none().py(px(5.)).border_t_1().border_color(rgb(c.line)));
        }
        list
    }

    fn document(self, inner: f32, poster_width: f32, width: f32, pad: f32, footer: &mut Option<Div>) -> Div {
        let panel = self;
        let mut media = Media::read(self.desk, self.id);
        if let Some(gap) = self.desk.gap(self.entry) {
            media.title = gap.title.clone();
            media.extras = vec![("ContextFileLines", "누락 권·화", gap.label())];
        } else if let Some(note) = self.entry.note(&self.desk.lib) {
            media.extras = vec![("ReaderBookmark", "주석", format!("{} · {}\n{}", note.label(), note.date, note.text))];
        }
        let audio = media.kind == Kind::Audio;
        let poster = panel.poster(poster_width, audio);
        if self.side {
            let data = panel.info(&media, inner, false);
            *footer = Some(row().w_full().flex_none().border_t_1().border_color(rgb(self.desk.c.line))
                .py(px(12.)).px(px(pad)).child(panel.actions(audio)));
            col().items_center().w_full().gap(px(16.)).pt(px(8.)).pb(px(16.))
                .child(poster).child(panel.heading(&media)).child(data).child(panel.captions())
        } else {
            let compact = width < 1080.;
            let stacked = width <= 610.;
            let gap = if stacked { 12. } else { 17. };
            let heading_width = if stacked { (inner - poster_width - gap).max(1.) } else { (inner * 0.2).clamp(165., 215.) };
            let side_width = if stacked { inner } else { inner - poster_width - gap * 2. - heading_width };
            let title = col().w(px(heading_width)).gap(px(7.)).flex_none()
                .child(panel.heading(&media))
                .child(panel.actions(audio).when(compact && !stacked, |n| n.mt(px(32.))))
                .child(panel.captions());
            let data = panel.info(&media, side_width, !compact);
            let head = row().w_full().items_start().flex_none().gap(px(gap)).child(poster).child(title);
            let body = if stacked { col().gap(px(6.)).w_full().child(head).child(data) } else { head.child(data) };
            body.py(px(16.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{audio_rate, detail_size, interface, reading_time};

    #[test]
    fn details_preserve_units_and_round_reading_time_up() {
        interface::with_language(0, || {
            assert_eq!(reading_time(f64::NAN), "-");
            assert_eq!(reading_time(0.), "-");
            assert_eq!(reading_time(140.), "3분");
            assert_eq!(reading_time(3599.), "1시간 0분");
            assert_eq!(reading_time(3600.1), "1시간 1분");
        });
        for (size, label) in [(0, "-"), (992, "992 B"), (1024, "1.00 KB"), (1_572_864, "1.50 MB")] {
            assert_eq!(detail_size(size), label);
        }
        assert_eq!(audio_rate("44100", true), "44.1 kHz");
        assert_eq!(audio_rate(" 48 ", true), "48 kHz");
        assert_eq!(audio_rate("192000", false), "192 kbps");
        assert_eq!(audio_rate("320", false), "320 kbps");
        for unknown in ["", "-1", "NaN", "inf", "0"] {
            assert_eq!(audio_rate(unknown, true), "");
            assert_eq!(audio_rate(unknown, false), "");
        }
    }
}

