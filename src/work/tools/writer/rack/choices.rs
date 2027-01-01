use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Choice {
    Zoom(u16),
    Device,
    PreviewZoom,
    AssetFilter,
    SearchScope,
    BookFont,
    CoverMode,
    CoverImage,
    AudioKind,
    CellAlign,
    ImageUnit,
    Ink(Option<usize>),
    Date,
    Family,
    Size(u8),
    First,
    Paragraph,
    Style,
    Marker,
}

const FONT: [(&str, &str); 4] = [("", "글꼴: 기본"), ("serif", "명조 계열"), ("sans-serif", "고딕 계열"), ("monospace", "고정폭")];
const SIZES: [u8; 13] = [0, 12, 14, 16, 18, 20, 24, 28, 32, 40, 48, 64, 72];
const FIRST: [(Option<i64>, &str, Command); 4] = [
    (None, "첫 줄: 책 스타일 따르기", InheritFirstLineIndent), (Some(0), "첫 줄 들여쓰기 없음", NoFirstLineIndent),
    (Some(1), "첫 줄 들여쓰기", FirstLineIndent), (Some(-1), "첫 줄 내어쓰기", HangingIndent),
];

impl Choice {
    pub(in crate::work::tools) fn select(self) -> bool {
        !matches!(self, Self::Ink(_) | Self::Date | Self::Paragraph | Self::Style | Self::Marker)
    }

    pub(in crate::work::tools) fn width(self, trigger: f32) -> f32 {
        let width = match self {
            Self::Paragraph | Self::Style | Self::Marker => return 300.,
            Self::Ink(_) => 250.,
            Self::Date => return 218.,
            _ => return trigger.max(146.),
        };
        trigger.max(interface::size(width))
    }
}

impl Desk {
    fn writer_fonts(&self) -> impl Iterator<Item = &crate::writer::Asset> {
        self.studio().session.iter().flat_map(|s| &s.project().assets).filter(|a| a.kind == "font")
    }

    pub(in crate::work::tools) fn writer_options(&self, pick: Choice) -> usize {
        match pick {
            Choice::Device | Choice::PreviewZoom => self.studio().device.view_options(pick),
            Choice::SearchScope => 2,
            Choice::AssetFilter => assets::FILTERS.len(),
            Choice::BookFont | Choice::CoverMode | Choice::CoverImage | Choice::AudioKind | Choice::CellAlign | Choice::ImageUnit | Choice::Ink(_) | Choice::Date => self.book_count(pick),
            Choice::Zoom(z) => zoom::levels(z).len(),
            Choice::Family => FONT.len() + self.writer_fonts().count(),
            Choice::Size(n) => SIZES.len() + usize::from(!SIZES.contains(&n)),
            Choice::First => FIRST.len(),
            Choice::Paragraph => 11 + self.studio().presets.formats.as_ref().map_or(0, |lib| lib.records.len()),
            Choice::Style => 12,
            Choice::Marker => 7,
        }
    }

    pub(in crate::work::tools) fn writer_label(&self, pick: Choice, i: usize) -> String {
        let name = match pick {
            Choice::Device | Choice::PreviewZoom => return self.studio().device.view_label(pick, i),
            Choice::SearchScope => ["현재 장", "책 전체"][i],
            Choice::AssetFilter => assets::FILTERS[i].1,
            Choice::BookFont | Choice::CoverMode | Choice::CoverImage | Choice::AudioKind | Choice::CellAlign | Choice::ImageUnit => return self.book_option(pick, i),
            Choice::Ink(_) | Choice::Date => return String::new(),
            Choice::Zoom(z) => return format!("{}%", zoom::levels(z)[i]),
            Choice::Family if i < FONT.len() => FONT[i].1,
            Choice::Family => return self.writer_fonts().nth(i - FONT.len()).map(|a| a.name.clone()).unwrap_or_default(),
            Choice::Size(_) if i == 0 => "크기: 기본",
            Choice::Size(n) => return format!("{} px", SIZES.get(i).unwrap_or(&n)),
            Choice::First => FIRST[i].1,
            _ => return String::new(),
        };
        editor_label(name).to_owned()
    }

    pub(in crate::work::tools) fn writer_selected(&self, pick: Choice, cx: &App) -> Option<usize> {
        let t = self.studio();
        let s = t.session.as_ref()?;
        let range = t.body.read(cx).range();
        match pick {
            Choice::Device | Choice::PreviewZoom => t.device.view_selected(pick),
            Choice::SearchScope => Some(usize::from(t.find.whole)),
            Choice::AssetFilter => Some(t.resources.filter),
            Choice::BookFont | Choice::CoverMode | Choice::CoverImage | Choice::AudioKind | Choice::CellAlign | Choice::ImageUnit => self.book_selected(pick),
            Choice::Zoom(z) => zoom::levels(z).binary_search(&z).ok(),
            Choice::Family => {
                let name = typography::attr(&s.marks(range.start), "fontFamily");
                FONT.iter().position(|&(key, _)| key == name).or_else(||
                    self.writer_fonts().position(|a| name.strip_prefix("font-") == Some(&a.id)).map(|i| i + FONT.len()))
            }
            Choice::Size(n) => Some(SIZES.iter().position(|&v| v == n).unwrap_or(SIZES.len())),
            Choice::First => {
                let mut rows = s.flow.rows[s.flow.selected_rows(&range)].iter().map(|row| &row.node.attrs["firstLineIndent"]);
                let first = rows.next()?;
                if rows.any(|v| v != first) { return None; }
                FIRST.iter().position(|&(v, _, _)| match v {
                    None => first.is_null(),
                    Some(n) => first.as_f64() == Some(n as f64),
                })
            }
            _ => None,
        }
    }

    pub(in crate::work::tools) fn writer_apply(&mut self, pick: Choice, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if i >= self.writer_options(pick) { return; }
        let (key, value) = match pick {
            Choice::Device | Choice::PreviewZoom => return self.apply_view_option(pick, i, w, cx),
            Choice::SearchScope => {
                let f = &mut self.studio_mut().find;
                f.whole = i == 1;
                f.buttons[5].focus(w, cx);
                cx.notify();
                return;
            }
            Choice::AssetFilter => return self.filter_assets(i, cx),
            Choice::BookFont | Choice::CoverMode | Choice::CoverImage | Choice::AudioKind | Choice::CellAlign | Choice::ImageUnit => return self.apply_book_option(pick, i, w, cx),
            Choice::Zoom(z) => {
                let value = zoom::levels(z)[i] as f32;
                self.studio().body.update(cx, |body, cx| body.set_zoom(value, None, cx));
                return;
            }
            Choice::First => return self.author_command(FIRST[i].2, w, cx),
            Choice::Family => {
                let name = if i < FONT.len() { FONT[i].0.to_owned() }
                    else if let Some(a) = self.writer_fonts().nth(i - FONT.len()) { format!("font-{}", a.id) }
                    else { return; };
                ("fontFamily", name)
            }
            Choice::Size(n) => ("fontSize", if i == 0 { String::new() } else { format!("{}px", SIZES.get(i).unwrap_or(&n)) }),
            _ => return,
        };
        self.writer_edit(w, cx, |s, r| s.mark_range(r, |marks| typography::style_text(marks, &[(key, &value)])));
    }

    pub(super) fn writer_picker(&self, pick: Choice, id: usize, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = self.studio();
        let at = t.body.read(cx).range().start;
        let node = &t.session.as_ref().unwrap().flow.row(at).node;
        let menu = Menu::ToolChoice(ToolChoice::Writer(pick));
        let first = pick == Choice::First;
        let enabled = if first { matches!(node.kind.as_str(), "paragraph" | "heading") } else { node.kind != "codeBlock" };
        let name = if let Some(i) = self.writer_selected(pick, cx) { self.writer_label(pick, i) }
            else if first && let Some(indent) = node.attrs["firstLineIndent"].as_f64() {
                format!("{}: {indent}em", interface::tr("첫 줄 들여쓰기·내어쓰기"))
            } else { interface::tr("첫 줄: 여러 설정").to_owned() };
        let face = Lettering::workspace(if first { 10. } else { 11. }, 400., c.ink);
        let caption = face.shape(&name, w);
        let width = match pick {
            Choice::First => {
                let longest = FIRST.iter().map(|(_, key, _)| face.shape(editor_label(key), w).width)
                    .fold(caption.width, Pixels::max);
                (f32::from(longest).ceil() + 34.).min(210.)
            }
            Choice::Family => 120.,
            _ => 90.,
        };
        let height = interface::size(28.).max(if first { 28. } else { 31. });
        let field = row().flex_none().w(px(width)).h(px(height))
            .pl(px(10.)).pr(px(4.)).gap(px(if first { 6. } else { 8. })).rounded(px(5.)).border_1().bg(rgb(c.soft))
            .border_color(rgb(c.line))
            .when(self.menu == menu && w.last_input_was_keyboard(), |n| n.shadow(style::choice_ring(c, false, true)))
            .child(div().min_w_0().flex_1().overflow_hidden().child(shaped_caption(caption, (face.size * 1.44).round())))
            .child(icon("ToolAngleDown", 12., c.ink));
        if !enabled { return field.opacity(0.4); }
        let hint = if first { INDENT_HINT }
            else { "선택한 글자에 적용합니다. 기본을 선택하면 글꼴·크기 지정을 해제하고 문단과 책의 서식을 따릅니다." };
        let option = t.toolbar.button(field, ("write-picker", id), c, cx, move |s, w, cx| s.pop(menu, w, cx));
        let option = self.tool_select_input(option, menu, cx);
        div().flex_none().child(explain(option, hint, c))
    }
}
