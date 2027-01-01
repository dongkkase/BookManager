//! The selected file's metadata is already available in the shelf index and
//! the asynchronous inspector. Rendering a panel must never reopen the file.
use super::*;
use crate::shell::BarButton;

mod directory;

// Text selection spans are ordered by ID within the entire detail panel.
const CAPTION_START: usize = 128;
const DUPLICATE_HEADING: usize = CAPTION_START + 3;
const DUPLICATE_FIELDS: usize = 4;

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
    interface::reading_duration((seconds / 60.).ceil() as usize)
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

fn detail_caption(name: &str, size: u64, resolution: Option<&str>) -> String {
    let size = detail_size(size);
    match resolution {
        Some(value) => format!("{}: {}, ({size})", interface::tr("해상도"), fallback(value, "-")),
        None => format!("{} ({size})", fallback(name, "-")),
    }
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
        let preview = desk.shelf_caption(Entry::Book(id));
        let title = preview.map_or_else(|| fallback(get("title"), &b.title), |info| info.title.clone());
        let mut series = preview.map_or_else(|| value("series", Field::Series), |info| info.series_or(&b.title).to_owned());
        if series.is_empty() && matches!(kind, Kind::Book | Kind::Comic) && !get("title").is_empty() {
            series = b.title.clone();
        }
        let artist = preview
            .map_or_else(|| fallback(&b.author, get("writer")), |info| info.writer.clone());
        let mut byline = artist.clone();
        let publisher = preview.map_or_else(|| fallback(&b.publisher, get("publisher")), |info| info.publisher.clone());
        let published = publication_date(&value("publish_date", Field::Published));
        let summary = desk.lib.summary(id).filter(|s| !s.is_empty()).unwrap_or_else(|| get("summary").to_owned());
        let terms = if let Some(info) = preview { fields_joined(&[&info.genre, &info.tags]) }
            else { fields_joined(&[&fallback(&b.genre, get("genre")), &value("tags", Field::Tags)]) };
        let tags = terms.split(", ").filter(|s| !s.is_empty()).map(str::to_owned).collect();
        let pages = preview.and_then(|info| info.pages).unwrap_or_else(||
            if b.pages > 0 { b.pages } else { get("page_count").parse().unwrap_or_default() });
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
                    ("ContextFileLines", "페이지수", desk.lib.page_count_label(id).unwrap_or_else(|| get("page_count").to_owned())),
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
    window: &'a Window,
    id: usize,
    entry: Entry,
    side: bool,
    cx: &'a Context<'b, Desk>,
}

// The cover and metadata span the same three auto tracks in the bottom
// panel. Share the extra height equally, after accounting for wrapped text.
fn detail_tracks(width: f32, gap: f32, items: [Div; 3]) -> Div {
    col().w(px(width)).gap(px(gap)).flex_none().children(
        items.map(|item| col().w_full().flex_shrink_0().flex_grow_1().child(item))
    )
}

fn wrapped(points: f32, weight: f32, ink: u32) -> Div {
    let font = interface::size(points);
    div().min_w_0().font(interface::ui_font(weight)).text_size(px(font))
        .line_height(px((font * 1.44).round())).text_color(rgb(ink))
}

impl Desk {
    // Both detail layouts use the same trigger. Moving to another cover
    // collapses a multi-selection before the dialog returns focus.
    pub(super) fn cover_trigger(&self, pic: Div, id: usize, stack_width: Option<f32>, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let key = BarButton::Browse("detail-pic", id);
        let handle = self.preview.trigger.get_or_init(|| cx.focus_handle().tab_stop(true));
        let passive = keyboard::is_passive();
        let focused = !passive && self.keys.focus_visible(handle, w);
        let over = if focused { 1. } else { self.bar_hover.amount(key) };
        let c = self.c;
        let alpha = (153. + over * 102.).round() as u32;
        let shade = rgba((mix(0x101627, c.accent, over) << 8) | alpha);
        let ink = mix(0xffffff, c.button, over);
        let zoom = center().absolute().rounded(px(6.)).bg(shade);
        let zoom = if let Some(width) = stack_width {
            super::batch::magnifier(zoom, width, ink)
        } else {
            zoom.bottom(px(8.)).right(px(7.)).size(px(24.)).child(icon("ZoomIn", 16., ink))
        };
        let pic = pic.child(zoom).when(!passive, |n| n.child(self.preview.anchor()))
            .when(focused, |n| n.child(canvas(|_, _, _| (), move |bounds, _, w, _| {
                if stack_width.is_some() {
                    super::batch::paint_selection_focus(w, bounds, c.accent);
                } else {
                    w.paint_quad(gpui::outline(bounds.inset(px(-5.)), rgb(c.accent), BorderStyle::default())
                        .border_widths(px(2.)).corner_radii(px(10.)));
                }
            }).absolute().inset_0()));
        let button = keyboard::click_with_focus(pic, "detail-pic".into(), Some(handle), cx,
            move |s, w, cx| s.preview_cover(id, cover::Source::Shelf, w, cx));
        if passive { button } else { self.bar_button(button, key, cx) }
    }
}

impl Panel<'_, '_> {
    fn text(self, node: Div, index: usize, text: String) -> Div {
        if keyboard::is_passive() { return node.child(text); }
        self.desk.selectable(node, Passage::Detail(self.entry), index, text, self.cx)
    }

    fn field_text(self, index: usize, value: &str, face: Lettering, width: f32, lines: Vec<ShapedLine>) -> Div {
        // CSS normal line height includes fallback glyphs. Keep the total height
        // identical when painting the panel, selecting text and drawing the overlay.
        let height: f32 = lines.iter().map(|line| f32::from(line.ascent.round() + line.descent.round())).sum();
        let step = (height / lines.len().max(1) as f32).max(1.);
        let node = if keyboard::is_passive() {
            shaped_paragraph(lines, width, step)
        } else {
            let paragraph = Paragraph::from_lines(value, face, step, lines);
            self.desk.selectable_paragraph(Passage::Detail(self.entry), index, paragraph, self.cx)
        };
        node.w(px(width))
    }

    fn field_name(self, index: usize, name: &str, face: Lettering, width: f32) -> Div {
        let label = face.shape(name, self.window);
        // At a fallback font boundary Blink includes the inherited tracking
        // in the span's fit. A uniform run still needs its entire advance.
        let tracking = if label.runs.len() > 1 { face.spacing * face.size } else { 0. };
        let lines = if label.width + px(tracking) <= px(width) {
            vec![label]
        } else {
            face.normal_lines(name, px(width), None, self.window)
        };
        self.field_text(index, name, face, width, lines)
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
            let weight = if heading { 500. } else { 570. };
            let button = click(wrapped(12., weight, c.accent).child(name.clone()), (key, i), self.cx, move |s,w,cx| {
                s.go(Route::Authors, w, cx);
                s.apply_search(name.clone(), w, cx);
            }).hover(|n| n.underline()).focus_visible(|n| n.underline());
            names = names.child(title_hint(button, tip, c));
        }
        names
    }

    fn title(self, index: usize, text: &str, width: f32) -> Div {
        let c = self.desk.c;
        let face = Lettering { size: interface::size(if self.side { 20. } else { 18. }), weight: 740., spacing: -0.025, ink: c.ink };
        let lines = face.normal_lines(text, px(width.max(1.)), None, self.window);
        let step = leading(face.size, 1.32);
        if keyboard::is_passive() {
            col().flex_none().when(self.side, |n| n.items_center())
                .children(lines.into_iter().map(|line| shaped_caption(line, step)))
        } else {
            let paragraph = Paragraph::from_lines(text, face, step, lines).centered(self.side);
            self.desk.selectable_paragraph(Passage::Detail(self.entry), index, paragraph, self.cx)
        }
    }

    fn heading(self, media: &Media, width: f32) -> Div {
        let c = self.desk.c;
        let mut head = col().w_full().flex_none().when(self.side, |n| n.items_center().text_center());
        if !media.series.is_empty() {
            head = head.child(self.text(wrapped(11., 500., c.muted).mb(px(3.)), 0, media.series.clone()));
        }
        let title = self.title(1, &media.title, width);
        let mut byline = row().w_full().mt(px(6.)).gap_x(px(7.)).gap_y(px(4.)).flex_wrap()
            .when(self.side, |n| n.justify_center());
        if !media.byline.is_empty() { byline = byline.child(self.authors(&media.byline, true)); }
        let face = Lettering::workspace(10., 650., c.accent);
        let format = face.shape(&self.desk.lib.books[self.id].format, self.window);
        byline = byline.child(center().px(px(5.)).py(px(2.)).rounded(px(4.)).bg(rgb(c.tint))
            .child(shaped_caption(format, leading(face.size, 1.45))));
        if !media.tags.is_empty() {
            let mut tags = row().min_w_0().gap(px(4.)).flex_wrap().when(self.side, |n| n.justify_center());
            for tag in &media.tags {
                tags = tags.child(wrapped(10., 530., c.muted).px(px(7.)).py(px(2.))
                    .rounded(px(3.)).bg(rgb(c.hover)).child(tag.clone()));
            }
            let hint = if media.kind == Kind::Pdf { "PDF 키워드" } else { "장르/키워드/카테고리" };
            byline = byline.child(title_hint(tags.id("detail-tags"), hint, c));
        }
        head.child(title).child(byline)
    }

    fn preview_button(self, pic: Div, id: usize) -> AnyElement {
        let mut shadows = css_shadow(0x0d153949, 9., 19.);
        shadows[0].spread_radius = px(-6.);
        shadows.extend(css_shadow(0x09102921, 2., 5.));
        self.desk.cover_trigger(pic.shadow(shadows), id, None, self.window, self.cx).into_any_element()
    }

    fn poster(self, width: f32, audio: bool) -> AnyElement {
        let id = self.id;
        let height = if audio { width } else { 1.5 * width };
        let pic = self.desk.picture(Entry::Book(id), width, height, false, CoverSlot::Detail, 0.);
        if !self.desk.has_picture(id) { return pic.into_any_element(); }
        self.preview_button(pic, id)
    }

    fn actions(self, audio: bool) -> Div {
        let id = self.id;
        let c = self.desk.c;
        let open = BarButton::Browse("detail-open", id);
        let more = BarButton::Browse("detail-more", id);
        let h = px(interface::size(28.).max(32.));
        let fill = mix(c.accent, c.tint, self.desk.bar_hover.amount(open));
        let expanded = self.desk.menu == Menu::DetailActions(id);
        let extra = if expanded { c.card } else { mix(c.card, c.hover, self.desk.bar_hover.amount(more)) };
        let entry = self.entry;
        let gap = self.desk.gap(entry).is_some();
        let face = Lettering::workspace(12., 800., c.button);
        let action = if gap { "폴더 열기" } else if audio { "듣기" } else { "읽기" };
        let start = center().flex_1().min_w_0().h(h).gap(px(if self.side { 6. } else { 8. })).rounded(px(4.)).bg(rgb(fill))
            .child(icon(if gap { "ContextFolderOpen" } else if audio { "DetailHeadphones" } else { "ReaderBookOpen" }, interface::size(18.), c.button))
            .child(shaped_caption(face.shape(interface::tr(action), self.window), leading(face.size, 1.25)));
        let start = click(start, "detail-open", self.cx, move |s,w,cx| s.show_entry(entry, w, cx))
            .active(move |n| n.bg(rgb(mix(c.accent, c.ink, 0.29))));
        let menu = click(center().flex_none().size(h).rounded(px(4.)).bg(rgb(extra))
            .child(icon("SidebarMore", interface::size(18.), c.ink)), "detail-more", self.cx,
            move |s,w,cx| s.pop(Menu::DetailActions(id), w, cx)).active(move |n| n.bg(rgb(c.tint)));
        row().w_full().gap(px(6.)).flex_none().child(self.hover(start, open))
            .child(title_hint(self.hover(menu, more), interface::more_actions(), c))
    }

    fn captions(self, kind: Kind) -> Div {
        let b = &self.desk.lib.books[self.id];
        let stamp = |key, seconds| {
            let value = self.desk.inspector.get(Entry::Book(self.id), key);
            if !value.is_empty() { value.to_owned() }
            else if seconds > 0 { format_date(seconds, true) } else { "-".into() }
        };
        let mut captions = col().w_full().flex_none().when(self.side, |n| n.text_center().items_center());
        let first = if self.side {
            DUPLICATE_HEADING + 1 + self.duplicate_count() * DUPLICATE_FIELDS
        } else { CAPTION_START };
        let resolution = (kind == Kind::Comic).then(|| self.desk.item_value(self.id, "resolution", Field::Resolution));
        for (i, caption) in [detail_caption(&b.name(), self.desk.lib.displayed_size(self.id), resolution.as_deref()),
            stamp("created", b.created_ms / 1000), stamp("modified", b.modified_ms / 1000)].into_iter().enumerate() {
            captions = captions.child(self.text(wrapped(10., 500., self.desk.c.muted)
                .line_height(px(leading(interface::size(10.), if self.side { 1.55 } else { 1.4 }))), first + i, caption));
        }
        captions
    }

    fn field(self, field: &FieldRow, i: usize, label_width: f32, field_width: f32, two: bool) -> Div {
        let (symbol, name, value) = field;
        let c = self.desk.c;
        let id = self.id;
        let face = Lettering::workspace(12., 500., c.muted);
        let symbol_size = 12. * interface::scale();
        let width = (label_width - symbol_size - 7.).max(1.);
        let title = row().w(px(label_width)).flex_none().gap(px(7.))
            .child(icon(symbol, symbol_size, c.muted))
            .child(self.field_name(i * 2 + 4, interface::tr(name), face, width));
        let path = *name == "전체 경로";
        let directory = matches!(self.entry, Entry::Folder(_));
        let mut data = row().flex_1().min_w_0().gap(px(5.))
            .when(!two && (!directory || self.side), |n| n.pl(px(10.))).when(two, |n| n.pr(px(12.)));
        if directory {
            let room = (field_width - label_width - if two { 20. } else if self.side { 10. } else { 0. }).max(1.);
            let face = Lettering::workspace(12., 570., c.ink);
            let indent = if two || self.side { 0. } else { 10. };
            let lines = if path || indent > 0. {
                face.path_lines(value, px(room), px(indent), self.window)
            } else {
                face.normal_lines(value, px(room), None, self.window)
            };
            data = data.child(self.field_text(i * 2 + 5, value, face, room, lines));
        } else if matches!(*name, "작가" | "제작진" | "아티스트") {
            data = data.child(self.authors(value, false));
        } else if *name == "링크" && let Some(link) = inspect::external_link(value) {
            data = data.child(click(line(value.clone(), 12., 570., c.accent).min_w_0().underline(), "detail-web",
                self.cx, move |_,_,cx| cx.open_url(&link)));
        } else {
            data = data.child(self.text(wrapped(12., 570., c.ink).flex_1(), i * 2 + 5, fallback(value, "-")));
        }
        if *name == "평점" && self.desk.lib.path(id).is_some() {
            let edit = center().flex_none().border_1().rounded(px(4.))
                .border_color(rgb(c.line))
                .h(px(interface::size(24.))).px(px(8.)).child(shaped_caption(
                    Lettering::workspace(11., 400., c.accent).shape(interface::tr("수정"), self.window), leading(interface::size(11.), 1.25)));
            let outlined = keyboard::was_focus_visible("detail-rating", self.window);
            let edit = click(edit, "detail-rating", self.cx, move |s,w,cx| s.rate_book(id, w, cx));
            data = data.child(edit.when(outlined, |n| n.on_mouse_down(MouseButton::Left,
                self.cx.listener(|s, _, w, cx| s.keys.keyboard_focus = w.focused(cx).map(|f| f.downgrade())))));
        }
        let data = data.id(("detail-field", i));
        let data = if matches!(*name, "작가" | "제작진" | "아티스트") && value != "-" {
            data
        } else {
            title_hint(data, fallback(value, "-"), c)
        };
        row().flex_1().gap(px(if two { 8. } else { 0. })).when(self.side, |n| n.py(px(5.))).child(title).child(data)
    }

    fn grid(self, fields: &[FieldRow], width: f32, two: bool) -> Div {
        let c = self.desk.c;
        let inset = if self.side { 0. } else if two { 18. } else { 12. };
        let space = width - inset * 2.;
        let label_width = if two { (space * 0.15).max(86.) }
            else if self.side { (space * 0.4).min(100.) }
            else if matches!(self.entry, Entry::Folder(_)) { space * 0.5 }
            else { (space * 0.3).max(78.) };
        let min_height = if self.side { interface::size(24.) } else if two { 28. } else { 24. };
        let columns = if two { 2 } else { 1 };
        let field_width = if two { (space - 8.) * 0.5 } else { space };
        let mut grid = col().px(px(inset)).py(px(if self.side { 10. } else { 7. }))
            .when_else(self.side, |n| n.w_full().flex_none(), |n| n.w(px(width)).flex_none());
        let count = fields.len();
        for (i, fields) in fields.chunks(columns).enumerate() {
            let mut line = row().w_full().flex_none().min_h(px(min_height))
                .gap(px(8.)).when((i + 1) * columns < count, |n| {
                    n.border_b_1().border_color(rgba((c.line << 8) | 0x99))
                });
            for (j, field) in fields.iter().enumerate() {
                line = line.child(self.field(field, i * columns + j, label_width, field_width, two));
            }
            if fields.len() < columns { line = line.child(grow()); }
            grid = grid.child(line);
        }
        grid
    }

    fn info(self, media: &Media, width: f32, two: bool) -> Div {
        let c = self.desk.c;
        let grid = self.grid(&media.rows, if self.side { width } else { (width - 1.) * 0.5 }, two);
        let mut extra = col().py(px(if self.side { 10. } else { 12. })).border_color(rgb(c.line))
            .when_else(self.side, |n| n.flex_none().w_full().border_t_1(), |n| n.flex_1().px(px(16.)).border_l_1());
        for (i, (symbol, name, text)) in media.extras.iter().enumerate() {
            let audio = media.kind == Kind::Audio;
            let inline = (audio && *name != "책설명") || *name == "등장인물";
            let room = if self.side { width } else { (width - 1.) * 0.5 - 33. };
            let label_width = if inline { 132f32.min(room * 0.65) } else { room };
            let icon_size = 12. * interface::scale();
            let color = if i == 0 { c.gold } else { c.ink };
            let face = Lettering::workspace(11., 700., color);
            let heading = row().w(px(label_width)).flex_none().gap(px(7.)).child(icon(symbol, icon_size, color))
                .child(self.field_name(64 + i * 2, interface::tr(name), face, (label_width - icon_size - 7.).max(1.)));
            let value = wrapped(11., 400., c.muted).when_else(inline, |n| n.flex_1().truncate(),
                |n| n.line_height(px(leading(face.size, 1.4))));
            let group = if inline { row().gap(px(10.)) } else { col().gap(px(5.)).when(audio, |n| n.mt(px(6.))) };
            extra = extra.child(group.w_full().flex_none().min_h(px(interface::size(24.)))
                .py(px(if audio { 4. } else { 6. })).child(heading)
                .child(self.text(value, 65 + i * 2, fallback(text, "-"))));
        }
        let card = if self.side {
            col().flex_none().w_full().border_y_1()
        } else {
            div().flex().flex_row().min_w_0().w(px(width)).border_l_1().flex_none()
        };
        card.border_color(rgb(c.line)).child(grid).child(extra)
    }
}

// The panel is a single non-shrinking section plus optional duplicate details.
// Reuse its measured bounds, including title and path wraps, without shaping twice.
pub(super) fn content_height(scroll: &ScrollHandle) -> Option<f32> {
    let first = scroll.bounds_for_item(0)?;
    let last = scroll.bounds_for_item(1).unwrap_or(first);
    let height = f32::from(last.bottom() - first.top());
    (height > 0.).then_some(height)
}

impl Desk {
    pub(super) fn media_panel(&self, entry: Entry, size: f32, side: bool, scroll: &ScrollHandle, w: &Window, cx: &Context<Self>) -> Div {
        let id = match entry {
            Entry::Folder(id) => id,
            _ => match entry.book(&self.lib) { Some(id) => id, None => return div() },
        };
        let panel = Panel { desk: self, window: w, id, entry, side, cx };
        let pad = if side { (self.width * 0.0135).clamp(16., 25.) } else { f32::from(self.browse_padding()) };
        let gutter = if side || scroll.max_offset().y > px(0.) { 10. } else { 0. };
        let width = if side { size } else { self.grid.width };
        let inner = (width - pad * 2. - if side { 0. } else { gutter }).max(1.);
        let poster_width = if side { (self.height * 0.15).clamp(108., 166.).min(inner) }
            else { (self.height * 0.095).clamp(73., 97.) };
        let mut footer = None;
        let sections = if matches!(entry, Entry::Folder(_)) {
            panel.directory(inner, poster_width, if side { width } else { width - gutter })
        } else {
            panel.document(inner, poster_width, if side { width } else { width - gutter }, pad, &mut footer)
        };
        let mut content = col().id("item-details").w_full().h_full().pl(px(pad))
            .pr(px(pad + if side { 0. } else { gutter })).when_else(keyboard::is_passive(), |n| n.overflow_hidden().relative().top(scroll.offset().y),
                |n| n.overflow_y_scroll().smooth_scroll(scroll).on_scroll(cx.listener(|_, _, _, cx| cx.notify())))
            .child(sections.flex_none());
        if !side && let Some(duplicates) = panel.duplicate_details(inner) {
            content = content.child(duplicates);
        }
        let layer = if keyboard::is_passive() {
            col().relative().w_full().flex_1().child(content)
        } else {
            self.scroll_layer(content, scroll, 8, cx)
        };
        col().size_full().child(layer.overflow_hidden()).children(footer)
            .when(!side && !self.manual_detail_height && !keyboard::is_passive(), |n| {
                // A fitting panel can change height while the scroll range stays zero.
                let measured = content_height(scroll);
                let check = scroll.clone();
                let id = cx.entity_id();
                n.on_children_prepainted(move |_, w, _| {
                    if content_height(&check) != measured {
                        w.on_next_frame(move |_, cx| cx.notify(id));
                    }
                })
            })
    }
}

impl Panel<'_, '_> {
    fn duplicate_count(self) -> usize {
        if !matches!(self.entry, Entry::Book(_)) { return 0; }
        self.desk.lib.duplicate_counts.get(&self.id).copied().unwrap_or(0)
    }

    fn duplicate_details(self, panel_width: f32) -> Option<Div> {
        let count = self.duplicate_count();
        if count == 0 { return None; }
        let c = self.desk.c;
        let width = (panel_width - 30.).max(1.);
        let score_width = if self.side { 40. } else { 58. };
        let name_width = if self.side { (width - 48.).max(1.) } else { (width - 74.).clamp(100., 180.) };
        let path_width = if self.side { width } else { (width - 74. - name_width).max(1.) };
        let score = Lettering::workspace(11., 500., c.ink);
        let title = Lettering::listing(11., 700., c.ink);
        let location = Lettering::workspace(11., 500., c.accent);
        let step = (score.size * 1.46).round();
        let paragraph = |index, text: &str, face, width, height, lines| {
            let node = if keyboard::is_passive() {
                shaped_paragraph(lines, width, height)
            } else {
                let p = Paragraph::from_lines(text, face, height, lines);
                self.desk.selectable_paragraph(Passage::Detail(self.entry), index, p, self.cx)
            };
            node.w(px(width))
        };
        let text = |index, value: &str, face: Lettering, width| {
            paragraph(index, value, face, width, step, face.normal_lines(value, px(width), None, self.window))
        };
        let heading = interface::translated!("중복 파일 검사 완료 (중복 {}건 발견)", count);
        let mut list = col().w_full().flex_none().mt(px(10.)).when(!self.side, |n| n.mb(px(16.))).py(px(10.)).px(px(14.))
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.line)).rounded(px(6.))
            .child(text(DUPLICATE_HEADING, &heading, Lettering { ink: c.gold, ..title }, width).mb(px(8.)));
        for (index, (path, bytes, value)) in self.desk.tracking.matches(self.id).enumerate() {
            let first = DUPLICATE_HEADING + 1 + index * DUPLICATE_FIELDS;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let ratio = format!("{}%", duplicates::percentage(value));
            let size = if bytes == 0 { "0 B".to_owned() } else { detail_size(bytes) };
            let size = text(first + 2, &size, Lettering { ink: c.muted, ..score }, name_width).id(("dup-size", index));
            let meta = col().min_w_0().w(px(name_width)).flex_none().gap(px(2.))
                .child(text(first + 1, &name, title, name_width))
                .child(title_hint(size, format!("{} B", number(bytes as usize)), c));
            // The percentage occupies one CSS grid cell, even at enlarged text sizes.
            let head = div().flex().flex_row().min_w_0().gap(px(8.))
                .child(paragraph(first, &ratio, score, score_width, step, vec![score.shape(&ratio, self.window)]))
                .child(meta);
            let path = path.to_string_lossy();
            let (lines, step) = location.code_lines(&path, px(path_width), self.window);
            let path = paragraph(first + 3, &path, location, path_width, step, lines);
            let item = if self.side { col().gap(px(8.)).child(head).child(path) }
                else { head.child(path) };
            list = list.child(item.w_full().flex_none().py(px(5.)).border_t_1().border_color(rgb(c.line)));
        }
        Some(list)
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
            // Controls register in construction order, including the byline.
            let heading = panel.heading(&media, inner);
            let data = panel.info(&media, inner, false);
            *footer = Some(row().w_full().flex_none().border_t_1().border_color(rgb(self.desk.c.line))
                .py(px(12.)).px(px(pad)).child(panel.actions(audio)));
            col().items_center().w_full().gap(px(16.)).pt(px(7.)).pb(px(18.))
                .child(poster).child(heading).child(data)
                .children(panel.duplicate_details(inner))
                .child(panel.captions(media.kind))
        } else {
            let compact = width < 1080.;
            let stacked = width <= 610.;
            let gap = if stacked { 12. } else { 17. };
            let heading_width = if stacked { (inner - poster_width - gap).max(1.) } else { (inner * 0.2).clamp(165., 215.) };
            let side_width = if stacked { inner } else { inner - poster_width - gap * 2. - heading_width };
            let title = detail_tracks(heading_width, if stacked { 6. } else { 7. }, [
                panel.heading(&media, heading_width), panel.actions(audio), panel.captions(media.kind),
            ]);
            let data = panel.info(&media, side_width, !compact);
            let head = row().w_full().items_stretch().flex_none().gap(px(gap)).child(poster).child(title);
            let body = if stacked { col().gap(px(6.)).w_full().child(head).child(data) } else { head.child(data) };
            body.py(px(16.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{audio_rate, detail_caption, detail_size, interface, reading_time};

    #[test]
    fn only_comics_use_resolution_in_the_cover_caption() {
        for (language, label) in [(0, "해상도"), (1, "Resolution"), (2, "解像度")] {
            interface::with_language(language, || {
                assert_eq!(detail_caption("01.cbz", 2048, Some("1200x1800")), format!("{label}: 1200x1800, (2.00 KB)"));
                assert_eq!(detail_caption("02.zip", 0, Some("")), format!("{label}: -, (-)"));
                assert_eq!(detail_caption("03.epub", 123, None), "03.epub (123 B)");
            });
        }
    }

    #[test]
    fn details_preserve_units_and_round_reading_time_up() {
        interface::with_language(0, || {
            assert_eq!(reading_time(f64::NAN), "-");
            assert_eq!(reading_time(0.), "-");
            assert_eq!(reading_time(140.), "3분");
            assert_eq!(reading_time(3599.), "1시간 0분");
            assert_eq!(reading_time(3600.1), "1시간 1분");
        });
        interface::with_language(1, || {
            assert_eq!(reading_time(140.), "3 min");
            assert_eq!(reading_time(3600.1), "1 hr 1 min");
            assert_eq!(reading_time(3_600_000.), "1,000 hr 0 min");
        });
        interface::with_language(2, || {
            assert_eq!(reading_time(140.), "3分");
            assert_eq!(reading_time(3599.), "1時間0分");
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

