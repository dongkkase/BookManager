use super::*;

impl Panel<'_, '_> {
    pub(super) fn directory(self, inner: f32, poster_width: f32, width: f32) -> Div {
        let desk = self.desk;
        let c = desk.c;
        let id = self.id;
        let dir = &desk.lib.folders[id];
        let entry = Entry::Folder(id);
        let details = desk.inspector.directory(entry);
        let pending = if desk.inspector.loading { interface::tr("집계 중…") } else { "-" };
        let amount = |v: Option<usize>| v.map(number).unwrap_or_else(|| pending.to_owned());
        let basic = !desk.lib.local && !dir.transient;
        let files = details.map(|s| s.files).or_else(|| basic.then_some(dir.count));
        let folders = details.map(|s| s.folders).or_else(|| basic.then_some(dir.children.len()));
        let mut notes = vec![
            interface::tr("하위 폴더 포함 · 숨김 항목 제외").to_owned(),
            interface::translated!("페이지당 {}초 기준 · 오디오북은 재생 시간 합산", 20),
        ];
        let mut pages = pending.to_owned();
        let mut time = pending.to_owned();
        if let Some(s) = details {
            pages = if s.missing_pages > 0 {
                notes.push(interface::tr("미확인 파일의 페이지 수와 독서 시간은 합계에서 제외됩니다. 폴더 스캔 후 다시 선택하면 갱신됩니다.").to_owned());
                interface::translated!("{}페이지 (미확인 파일 {}개)", number(s.pages), number(s.missing_pages))
            } else { number(s.pages) };
            time = if s.seconds > 0. { reading_time(s.seconds) } else { interface::translated!("{}분", 0) };
            if s.missing_time > 0 { time = interface::translated!("{} (미확인 파일 {}개)", time, number(s.missing_time)); }
            if s.unreadable > 0 { notes.push(interface::translated!("읽을 수 없는 하위 폴더 {}개는 합계에서 제외되었습니다.", number(s.unreadable))); }
        } else if dir.transient {
            notes.push(interface::tr("폴더를 열면 바로 아래의 도서와 폴더를 확인할 수 있습니다.").to_owned());
        } else if desk.lib.local && !desk.inspector.loading && !keyboard::is_passive() {
            notes.push(interface::tr("폴더 정보를 불러오지 못했습니다. 폴더를 다시 선택해 주세요.").to_owned());
        }
        let date = |n| if n > 0 { format_date(n, true) } else { "-".to_owned() };
        let rows = [
            ("DetailFolder", "폴더명", dir.name.clone()),
            ("ContextFolderOpen", "전체 경로", dir.path.to_string_lossy().into_owned()),
            ("DetailFile", "파일 수", amount(files)),
            ("DetailFolder", "하위 폴더 수", amount(folders)),
            ("ContextFileLines", "페이지수", pages),
            ("ReaderBookOpen", "예상 독서 시간", time),
            ("DetailCalendarDays", "생성일", date(details.map_or(dir.created, |s| s.created))),
            ("DetailClock", "수정일", date(details.map_or(dir.latest, |s| s.modified))),
        ];
        let heading = col().w_full().flex_none().gap(px(3.)).when(self.side, |n| n.text_center().items_center())
            .child(label("폴더", 11., 500., c.muted))
            .child(self.text(wrapped(if self.side { 20. } else { 18. }, 740., c.ink), 0, dir.name.clone()));
        let mut captions = col().w_full().flex_none().gap(px(if self.side { 8. } else { 22. }));
        for (i, note) in notes.into_iter().enumerate() {
            captions = captions.child(self.text(wrapped(11., 500., c.muted).line_height(px(interface::size(19.))), 32 + i, note));
        }
        let cover = desk.loaded_covers(entry).first().copied();
        let height = poster_width * 1.5;
        let poster = if let Some(book) = cover {
            let key = BarButton::Browse("detail-pic", book);
            let amount = desk.bar_hover.amount(key);
            let frame = desk.book_cover(book, poster_width, height, 4.).relative()
                .shadow(shadow(0x0d153931, 6., 14.))
                .when(!keyboard::is_passive(), |n| n.child(desk.preview.anchor()))
                .child(center().absolute().left(px(3.)).top(px(3.)).size(px(26.)).rounded(px(5.)).bg(rgb(c.card))
                    .child(icon("DetailFolder", 18., c.accent)))
                .when(amount > 0., |n| n.child(center().absolute().bottom(px(7.)).right(px(7.))
                    .size(px(24.)).rounded_full().bg(rgba(0x121c2cd4)).opacity(amount).child(icon("ZoomIn", 16., 0xffffff))));
            self.hover(click(frame, "detail-pic", self.cx, move |s,w,cx| {
                s.preview_cover(book, cover::Source::Book, w, cx);
            }), key).into_any_element()
        } else { desk.file_art(poster_width, height, true).flex_none().into_any_element() };
        if self.side {
            let info = self.grid(&rows, inner, false).border_y_1().border_color(rgb(c.line));
            return col().items_center().w_full().gap(px(16.)).pt(px(8.)).pb(px(16.))
                .child(poster).child(heading).child(info).child(captions);
        }
        let stacked = width <= 610.;
        let gap = if stacked { 12. } else { 17. };
        let text_width = if stacked { inner - poster_width - gap } else { (inner * 0.2).clamp(165., 215.) };
        let data_width = if stacked { inner } else { inner - poster_width - gap * 2. - text_width };
        let info = self.grid(&rows, data_width - 1., width >= 1080.).w(px(data_width))
            .flex_none().border_l_1().border_color(rgb(c.line));
        let intro = col().w(px(text_width)).flex_none().gap(px(29.)).child(heading).child(captions);
        let head = row().w_full().flex_none().items_start().gap(px(gap)).child(poster).child(intro);
        let main = if stacked { col().w_full().gap(px(6.)).child(head).child(info) } else { head.child(info) };
        main.py(px(16.))
    }
}
