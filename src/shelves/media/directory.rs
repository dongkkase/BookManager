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
            ("DetailCalendarDays", "생성일", date(details.map_or(dir.created_ms / 1000, |s| s.created))),
            ("DetailClock", "수정일", date(details.map_or(entry.date(&desk.lib), |s| s.modified))),
        ];
        let stacked = !self.side && width <= 610.;
        let gap = if stacked { 12. } else { 17. };
        let text_width = if self.side { inner } else if stacked { (inner - poster_width - gap).max(1.) }
            else { (inner * 0.2).clamp(165., 215.) };
        let face = Lettering { size: interface::size(if self.side { 20. } else { 18. }), weight: 740., spacing: -0.025, ink: c.ink };
        let mut heading = col().w_full().flex_none().gap(px(3.)).pb(px(6.))
            .when(self.side, |n| n.text_center().items_center())
            .child(label("폴더", 11., 500., c.muted).line_height(px(leading(interface::size(11.), 1.45))));
        if self.side {
            heading = heading.child(self.text(wrapped(20., 740., c.ink).line_height(px(leading(face.size, 1.32))), 0, dir.name.clone()));
        } else {
            heading = heading.child(self.directory_text(0, &dir.name, face, text_width, 1.32));
        }
        let cover = desk.loaded_covers(entry).first().copied();
        let height = poster_width * 1.5;
        let poster = if let Some(book) = cover {
            let frame = desk.book_cover(book, poster_width, height, 5.).relative()
                .child(stack::folder_badge(c));
            self.preview_button(frame, book)
        } else { desk.file_art(poster_width, height, true).flex_none().into_any_element() };

        let caption = Lettering::workspace(11., 500., c.muted);
        let mut captions = notes.iter().enumerate().map(|(i, note)| {
            self.directory_text(32 + i, note, caption, text_width, 1.5)
        });
        if self.side {
            let info = self.grid(&rows, inner, false);
            return col().items_center().w_full().gap(px(16.)).pt(px(7.)).pb(px(18.))
                .child(poster).child(heading).child(info)
                .children(captions.map(|caption| caption.mt(px(8.))));
        }
        let data_width = if stacked { inner } else { inner - poster_width - gap * 2. - text_width };
        let info = self.grid(&rows, data_width, width >= 1080.);
        let row_gap = if stacked { 6. } else { 7. };
        let intro = detail_tracks(text_width, row_gap, [
            heading, captions.next().expect("scope"), captions.next().expect("reading time basis"),
        ]);
        let head = row().w_full().items_stretch().flex_none().gap(px(gap)).child(poster).child(intro);
        let body = if stacked { col().gap(px(row_gap)).w_full().child(head).child(info) } else { head.child(info) };
        col().w_full().py(px(16.)).gap(px(row_gap)).child(body)
            .children(captions.map(|caption| caption.ml(px(poster_width + gap))))
    }

    fn directory_text(self, index: usize, text: &str, face: Lettering, width: f32, ratio: f32) -> Div {
        let step = leading(face.size, ratio);
        if keyboard::is_passive() {
            shaped_paragraph(face.normal_lines(text, px(width), None, self.window), width, step)
        } else {
            let paragraph = Paragraph::new(text, face, width, step, self.window);
            self.desk.selectable_paragraph(Passage::Detail(self.entry), index, paragraph, self.cx).w(px(width))
        }
    }
}
