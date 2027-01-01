//! Key labels follow the platform chosen for the guide. Changing this choice
//! never changes the application's shortcuts or saved keyboard settings.
use super::*;
pub(super) mod layout;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const TABLE:&str=include_str!("../../../assets/shortcuts.tsv");

struct Row {
    key:[&'static str;2],
    title:[&'static str;3],
}

pub(super) struct Section {
    pub(super) id:&'static str,
    icon:&'static str,
    title:[&'static str;3],
    rows:Vec<Row>,
}

pub(super) static SECTIONS:LazyLock<Vec<Section>>=LazyLock::new(||{
    let mut items:Vec<Section>=vec![];
    for line in TABLE.lines(){
        let mut fields=line.split('\t');
        let [a,b,ko,en,ja]=std::array::from_fn(|_|fields.next().unwrap_or_default());
        if let Some(id)=a.strip_prefix('@') {
            items.push(Section{id,icon:b,title:[ko,en,ja],rows:vec![]});
        }else if let Some(group)=items.last_mut(){
            group.rows.push(Row{key:[a,b],title:[ko,en,ja]});
        }
    }
    items
});

fn normalized(source:&str)->String {
    source.nfkc().flat_map(char::to_lowercase).collect::<String>()
        .replace('⌘',"cmd").replace("command","cmd").replace('⌥',"alt")
        .replace("option","alt").replace("control","ctrl").split_whitespace().collect()
}

fn matched(language:usize,mac:bool,section:usize,query:&str)->Vec<(&'static Section,Vec<&'static Row>)>{
    let term=normalized(query);
    SECTIONS.iter().enumerate().filter(|(i,_)|section==0 || section==i+1).filter_map(|(_,s)|{
        let all=term.is_empty() || normalized(s.title[language]).contains(&term);
        let rows=s.rows.iter().filter(|row|all ||
            normalized(&format!("{} {} {}",s.title[language],row.title[language],row.key[usize::from(mac)])).contains(&term)
        ).collect::<Vec<_>>();
        (!rows.is_empty()).then_some((s,rows))
    }).collect()
}

impl Desk {
    #[cfg(feature = "visual-checks")]
    pub(super) fn shortcut_count(&self, cx: &App) -> usize {
        let g = self.active_guide();
        matched(interface::current(), g.mac, g.section, &g.search.read(cx).content).iter().map(|(_, rows)| rows.len()).sum()
    }

    pub(super) fn shortcuts_view(&self, g: &Guide, width: f32, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let lang = interface::current();
        let query = g.search.read(cx);
        let wide = width >= 750.;
        let active = g.highlight == Some(Action::Search);
        let pill = |action, id, title: &str, selected| {
            let (ink, background) = self.bar_colors(shell::BarButton::Guide(g.dialog, id), selected);
            let face = Lettering::workspace(12., if selected { 690. } else { 550. }, ink);
            let button = row().flex_none().min_h(px(header_hit().max(31.))).px(px(11.)).py(px(6.)).rounded(px(7.))
                .bg(background).child(shaped_caption(face.shape(title, w), face.size * 1.45));
            self.guide_button(g, action, id, button, cx)
        };
        let mut field = row().group("guide-filter").flex_1().min_w(px(if wide { 0. } else { width.min(214.) })).gap(px(9.))
            .h(px(interface::size(28.) + 2.)).text_size(px(interface::size(12.))).text_color(rgb(c.ink))
            .bg(rgb(c.card)).rounded(px(9.)).px(px(13.)).border_1().border_color(rgb(if active { c.accent } else { c.edge }))
            .when(active, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), offset: Default::default(), blur_radius: px(0.), spread_radius: px(2.), inset: false,
            }]))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.activate_guide(Action::Search, w, cx)))
            .child(icon("Search", 16., c.muted))
            .child(TextInput::padded(&g.search, row().min_w_0().flex_1().h_full()));
        if !query.content.is_empty() {
            // Chromium's search cancel control is inside the text field, outside the Tab order.
            let side = interface::size(12.);
            let clear = center().id("clear-guide-search").size(px(side)).flex_none().cursor_pointer()
                .when(!active, |n| n.opacity(0.)).group_hover("guide-filter", |n| n.opacity(1.))
                .child(canvas(|_, _, _| (), move |area, _, w, _| {
                    let at = area.center();
                    let r = px(side * 0.26);
                    let mut path = PathBuilder::stroke(px(side * 0.14));
                    for dx in [r, -r] {
                        path.move_to(point(at.x - dx, at.y - r));
                        path.line_to(point(at.x + dx, at.y + r));
                    }
                    if let Ok(path) = path.build() { w.paint_path(path, rgb(mix(c.accent, c.muted, 0.5))); }
                }).size_full())
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(|s, _, w, cx| {
                    s.focus_guide(Action::Search, w, cx);
                    s.active_guide().search.update(cx, |q, cx| q.reset(w, cx));
                    cx.stop_propagation();
                }));
            field = field.child(clear);
        }
        let mut platforms = row().flex_none().bg(rgb(c.soft)).p(px(4.)).gap(px(2.)).rounded(px(9.));
        for (i, (mac, title)) in [(true, "macOS"), (false, "Windows")].into_iter().enumerate() {
            platforms = platforms.child(pill(Action::Platform(mac), 20 + i, title, g.mac == mac));
        }
        let header = row().w_full().gap(px(9.)).flex_none().when(!wide, |n| n.flex_wrap()).child(field).child(platforms);
        let mut topics = row().id(if g.dialog { "topics-dialog" } else { "topics" }).w_full().flex_none()
            .when(wide, |n| n.flex_wrap())
            .mt(px(12.)).py(px(3.)).gap(px(4.));
        for (index, name) in std::iter::once(interface::tr("전체")).chain(SECTIONS.iter().map(|s| s.title[lang])).enumerate() {
            topics = topics.child(pill(Action::Topic(index), 30 + index, name, g.section == index));
        }
        let hint = interface::format("입력 중에는 편집 명령이 우선합니다. EPUB 본문에서 {}+K는 링크 편집입니다.", &[if g.mac { "⌘" } else { "Ctrl" }]);
        let mut entries = col().w_full().gap(px(if wide { 18. } else { 10. })).pb(px(16.));
        let mut pair = None;
        let visible = matched(lang, g.mac, g.section, &query.content);
        if visible.is_empty() {
            entries = entries.child(label("일치하는 단축키가 없습니다.", 12., 400., c.ink));
        }
        let initial = g.section == 0 && query.content.is_empty();
        let reserved = if initial || g.results.max_offset().y > px(0.) { 10. } else { 0. };
        let two_columns = wide && visible.len() > 1;
        let inner = width - 7. - reserved;
        let mut layout = g.layout.borrow_mut();
        layout.prepare(inner, wide, c);
        for (topic, rows) in visible {
            let long = rows.len() > 24;
            let space = if two_columns && !long { (inner - 18.) * 0.5 } else { inner };
            let card = layout.section(topic, &rows, space, g.mac, c, w);
            if two_columns && !long {
                if let Some(first) = pair.take() {
                    entries = entries.child(row().w_full().items_start().gap(px(18.)).flex_none().child(first).child(card.flex_1()));
                } else { pair = Some(card.flex_1()); }
            } else {
                if let Some(first) = pair.take() {
                    entries = entries.child(row().w_full().items_start().gap(px(18.)).flex_none().child(first).child(grow()));
                }
                entries = entries.child(card.w_full().flex_none());
            }
        }
        if let Some(first) = pair {
            entries = entries.child(row().w_full().items_start().gap(px(18.)).flex_none().child(first).child(grow()));
        }
        let scroll = col().id(if g.dialog { "guide-results-dialog" } else { "guide-results" })
            .size_full().min_h_0().overflow_y_scroll().pl(px(2.)).pr(px(5. + reserved)).pt(px(3.)).child(entries.flex_none());
        let topics = if wide { topics.into_any_element() }
            else { self.horizontal_strip(shell::Strip::Topics, topics, cx).into_any_element() };
        let hint_width = (width - 23.).max(1.);
        let note = Lettering::workspace(11., 400., c.muted);
        let lines = note.normal_lines(&hint, px(hint_width), None, w);
        col().size_full().min_h_0().child(header).child(topics)
            .child(row().w_full().flex_none().mt(px(8.)).mb(px(14.)).gap(px(9.)).child(icon("Info", 14., c.muted))
                .child(shaped_paragraph(lines, hint_width, note.size * 1.5)))
            .child(self.guide_scroller(g, scroll, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{TABLE,SECTIONS,matched,normalized};
    use std::collections::HashSet;

    #[test]
    fn all_sections_have_two_key_labels_and_three_languages(){
        assert_eq!(SECTIONS.len(),12);
        assert_eq!(SECTIONS.iter().map(|s|s.rows.len()).sum::<usize>(),154);
        assert!(TABLE.lines().all(|s|s.split('\t').count()==5 && s.split('\t').all(|s|!s.trim().is_empty())));
        let mut ids=HashSet::new();
        for s in SECTIONS.iter(){
            assert!(ids.insert(s.id));
            assert!(!s.rows.is_empty());
        }
    }

    #[test]
    fn shortcuts_follow_platform_topic_and_unicode_search(){
        assert_eq!(normalized(" ⌘ + ⌥ + Ｓ "),normalized("Command+Option+S"));
        assert_eq!(normalized("Ｃｏｎｔｒｏｌ ＋ ｓ"),"ctrl+s");
        assert!(!matched(0,true,0,"Command + S").is_empty());
        assert!(matched(0,false,0,"Command + S").is_empty());
        assert!(!matched(0,false,0,"Control+S").is_empty());
        assert_eq!(matched(1,false,1,"Library")[0].0.id,"library");
        assert!(matched(1,false,1,"Ctrl+Shift+S").is_empty());
        assert!(!matched(2,true,0,"ページ").is_empty());
        assert!(matched(2,true,0,"zz_nothing").is_empty());
    }
}
