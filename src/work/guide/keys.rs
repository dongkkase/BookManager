//! Key labels follow the platform chosen for the guide. Changing this choice
//! never changes the application's shortcuts or saved keyboard settings.
use super::*;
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

fn lines(rows: &[&Row], lang: usize, mac: bool, c: Colors) -> Div {
    let mut body = col().flex_1().min_w_0();
    for (i, item) in rows.iter().enumerate() {
        let key = item.key[usize::from(mac)];
        let code = div().rounded(px(5.)).px(px(7.)).py(px(3.)).max_w(relative(0.58)).flex_none().bg(rgb(c.soft))
            .border_1().border_b_2().border_color(rgb(c.line)).font(interface::ui_font(600.))
            .text_size(px(interface::size(11.))).line_height(px(interface::size(11.) * 1.45))
            .text_color(rgb(c.ink)).text_right().child(key);
        body = body.child(row().w_full().gap(px(9.)).py(px(9.)).flex_none()
            .when(i != 0, |n| n.border_t_1().border_color(rgb(c.line)))
            .child(paragraph(item.title[lang].to_owned(), 12., c.ink).flex_1().min_w_0()).child(code));
    }
    body
}

fn block(topic: &Section, rows: Vec<&Row>, wide: bool, mac: bool, lang: usize, c: Colors) -> Div {
    let top = row().id(topic.id).gap(px(9.)).mb(px(12.)).child(icon(topic.icon, 16., c.accent))
        .child(view::heading(topic.title[lang].to_owned(), c))
        .child(label(number(rows.len()), 11., 500., c.muted));
    let mut result = view::section(c).child(top);
    if wide && rows.len() > 24 {
        let (left, right) = rows.split_at(rows.len().div_ceil(2));
        result = result.child(row().w_full().items_start().gap(px(32.))
            .child(lines(left, lang, mac, c)).child(lines(right, lang, mac, c)));
    } else {
        result = result.child(lines(&rows, lang, mac, c));
    }
    result
}

impl Desk {
    #[cfg(feature = "visual-checks")]
    pub(super) fn shortcut_count(&self, cx: &App) -> usize {
        let g = self.active_guide();
        matched(interface::current(), g.mac, g.section, &g.search.read(cx).content).iter().map(|(_, rows)| rows.len()).sum()
    }

    pub(super) fn shortcuts_view(&self, g: &Guide, width: f32, cx: &Context<Self>) -> Div {
        let c = self.c;
        let lang = interface::current();
        let query = g.search.read(cx);
        let wide = width >= 750.;
        let active = g.highlight == Some(Action::Search);
        let field = row().flex_1().min_w(px(if wide { 0. } else { width.min(214.) })).gap(px(9.))
            .h(px(interface::row_height(30.))).text_size(px(interface::size(12.))).text_color(rgb(c.ink))
            .bg(rgb(c.card)).rounded(px(9.)).px(px(13.)).border_1().border_color(rgb(if active { c.accent } else { c.edge }))
            .when(active, |n| n.shadow(vec![BoxShadow {
                color: rgb(c.tint).into(), offset: Default::default(), blur_radius: px(0.), spread_radius: px(2.), inset: false,
            }]))
            .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.activate_guide(Action::Search, w, cx)))
            .child(icon("Search", 16., c.muted)).child(div().min_w_0().flex_1().child(g.search.clone()));
        let mut platforms = row().flex_none().bg(rgb(c.soft)).p(px(4.)).gap(px(2.)).rounded(px(9.));
        for (i, (mac, title)) in [(true, "macOS"), (false, "Windows")].into_iter().enumerate() {
            platforms = platforms.child(self.guide_button(g, Action::Platform(mac), 20 + i,
                pill(title.to_owned(), g.mac == mac, c), cx));
        }
        let header = row().w_full().gap(px(9.)).flex_none().when(!wide, |n| n.flex_wrap()).child(field).child(platforms);
        let mut topics = row().id(if g.dialog { "topics-dialog" } else { "topics" }).w_full().flex_none()
            .when(wide, |n| n.flex_wrap())
            .mt(px(12.)).py(px(3.)).gap(px(4.));
        for (index, name) in std::iter::once(interface::tr("전체")).chain(SECTIONS.iter().map(|s| s.title[lang])).enumerate() {
            topics = topics.child(self.guide_button(g, Action::Topic(index), 30 + index, pill(name.to_owned(), g.section == index, c), cx));
        }
        let hint = interface::format("입력 중에는 편집 명령이 우선합니다. EPUB 본문에서 {}+K는 링크 편집입니다.", &[if g.mac { "⌘" } else { "Ctrl" }]);
        let mut entries = col().w_full().gap(px(if wide { 18. } else { 10. })).pb(px(16.));
        let mut pair = None;
        let visible = matched(lang, g.mac, g.section, &query.content);
        if visible.is_empty() {
            entries = entries.child(label("일치하는 단축키가 없습니다.", 12., 400., c.ink));
        }
        let reserved = if g.results.max_offset().y > px(0.) { 10. } else { 0. };
        let two_columns = wide && visible.len() > 1;
        for (topic, rows) in visible {
            let long = rows.len() > 24;
            let card = block(topic, rows, wide, g.mac, lang, c);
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
        col().size_full().min_h_0().child(header).child(topics)
            .child(row().w_full().flex_none().mt(px(8.)).mb(px(14.)).gap(px(9.)).child(icon("Info", 14., c.muted))
                .child(paragraph(hint, 11., c.muted).line_height(px(interface::size(11.) * 1.5)).flex_1().min_w_0()))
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
