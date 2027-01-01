use super::*;
use crate::style::title_hint;
use web::Engine;

pub(super) const ENGINES: [Engine; 3] = [Engine::Google, Engine::Bing, Engine::Naver];

#[derive(Default, Clone)]
pub(super) enum Origin {
    #[default]
    Local,
    Archive(PathBuf, String),
    Catalog,
    Web(Engine),
}

impl Origin {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Local => "이미지 파일",
            Self::Archive(..) => "책 내부 이미지",
            Self::Catalog => "표지 검색",
            Self::Web(Engine::Google) => "Google 이미지",
            Self::Web(Engine::Bing) => "Bing 이미지",
            Self::Web(Engine::Naver) => "네이버 이미지",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Capability {
    pub append: bool,
    pub backup: bool,
    pub renumber: bool,
}

impl Capability {
    pub fn new(q: &Queue) -> Self {
        let mut choices = Self { append: true, backup: q.checked == 0, renumber: q.checked == 0 };
        for file in q.files.iter().filter(|file| file.checked) {
            let media = Media::of(&file.path);
            choices.append &= matches!(media, Media::Comic | Media::Book);
            choices.renumber |= media == Media::Comic;
            choices.backup |= Options::default().method(&file.path) == Method::Replace;
        }
        choices
    }
}

impl Editor {
    pub(super) fn policy(&self) -> Options {
        Options {
            prepend: self.options.prepend && self.capability.append,
            renumber: self.options.renumber && self.capability.renumber,
            backup: self.options.backup && self.capability.backup,
        }
    }
}

impl Desk {
    pub(in crate::work::tools) fn art_providers(&self) -> Vec<Provider> {
        let t = &self.work.tools.covers;
        t.prefs.policy.list(t.media())
    }

    pub(in crate::work::tools) fn art_provider_enabled(&self, i: usize) -> bool {
        let t = &self.work.tools.covers;
        self.art_providers().get(i).is_some_and(|&item| {
            item == Provider::Unified || t.prefs.policy.targets(t.media(), item).is_ok()
        })
    }

    pub(in crate::work::tools) fn cover_choice(&self, slot: usize) -> usize {
        let t = &self.work.tools.covers;
        match slot {
            0 => usize::from(!t.by_group),
            1 => usize::from(t.policy().prepend),
            3 => self.art_providers().iter().position(|&v| v == t.source()).unwrap_or_default(),
            _ => ENGINES.iter().position(|v| *v == t.search.engine).unwrap_or_default(),
        }
    }

    pub(in crate::work::tools) fn choose_cover_option(&mut self, slot: usize, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = &mut self.work.tools.covers;
        match slot {
            0 if t.report.is_none() => self.set_art_scope(index == 0, w, cx),
            1 if t.report.is_none() && t.capability.append => {
                t.options.prepend = index == 1;
                t.options.renumber = index == 1;
            }
            3 => {
                let media = t.media();
                let Some(item) = t.prefs.policy.list(media).get(index).copied() else { return; };
                if item != Provider::Unified && t.prefs.policy.targets(media, item).is_err() { return; }
                if t.source() != item { t.search.reset(w, cx); }
                t.prefs.selected = Some(item);
            }
            2 if let Some(engine) = ENGINES.get(index) => {
                t.search.reset(w, cx);
                t.search.engine = *engine;
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn art_options(&self, layout: panel::Layout, window: &Window, cx: &Context<Self>) -> Div {
        let c = self.c;
        let t = &self.work.tools.covers;
        let q = &self.work.queues[SLOT];
        let n = q.files.len();
        let enabled = t.report.is_none();
        let selected = q.checked == n && n > 0;
        let all_key = shell::BarButton::ToolAction("tool-check-all", 0);
        let group_key = shell::BarButton::ToolAction("art-collapse-all", 0);
        let all_over = if selected { 1. } else { self.bar_hover.amount(all_key) };
        let group_over = self.bar_hover.amount(group_key);
        let mark = if selected { "SquareCheck" } else if q.checked > 0 { "SquareMinus" } else { "Square" };
        let all = center().size(px(style::header_hit())).rounded(px(8.)).bg(rgb(mix(c.card, c.tint, all_over)))
            .child(icon(mark, 16., mix(c.muted, c.accent, all_over)));
        let folded = !t.groups.closed.is_empty();
        let name = if folded { "전체 펼치기" } else { "전체 접기" };
        let ink = mix(c.ink, c.accent, group_over);
        let toggle = center().gap(px(6.)).rounded(px(8.)).border_1().border_color(rgb(c.line))
            .h(px(style::header_hit())).px(px(10.)).bg(rgb(mix(c.card, c.tint, group_over)))
            .child(icon(if folded { "ListTree" } else { "ListCollapse" }, 15., ink))
            .child(label(name, 12., 550., ink));
        let mut left = row().flex_none().gap(px(6.));
        if n == 0 {
            left = left.child(all.opacity(0.45)).child(toggle.opacity(0.45));
        } else {
            let all = click(all, "tool-check-all", cx, |s, _, _| {
                let q = &mut s.work.queues[SLOT];
                q.check_all(q.checked != q.files.len());
            });
            let toggle = click(toggle, "art-collapse-all", cx, |s, _, cx| {
                s.work.tools.covers.groups.toggle_all();
                cx.notify();
            });
            left = left.child(title_hint(self.bar_button(all, all_key, cx), "전체 선택/해제", c))
                .child(self.bar_button(toggle, group_key, cx));
        }
        let hint = if t.by_group { "폴더 그룹을 선택해 표지를 지정하세요. 같은 그룹의 체크한 파일에 적용됩니다." }
            else { "목록에서 파일을 선택해 각각 표지를 지정하세요." };
        let select = |slot, choices: usize, padding: f32, enabled| {
            let kind = ToolChoice::Cover(slot);
            let font = style::Lettering::workspace(12., 400., c.ink);
            let width = (0..choices).map(|i| font.shape(&self.tool_option(kind, i), window).width)
                .max().unwrap_or_default();
            self.tool_select(kind, self.cover_choice(slot), slot + 6, enabled, cx).w(width.ceil() + px(padding))
        };
        let scope = select(0, 2, 39., enabled);
        let method = select(1, if t.capability.append { 2 } else { 1 }, 39., enabled && t.capability.append);
        let mode_hint = if !t.capability.append { "선택한 형식에 맞춰 표지를 교체합니다. 첫 페이지에 표지 추가는 모든 적용 대상이 지원할 때만 사용할 수 있습니다." }
            else if t.policy().prepend { "기존 표지와 모든 페이지를 유지합니다." }
            else { "기존 표지 이미지를 새 이미지로 바꿉니다." };
        let gap = if layout.compact { 6. } else { 10. };
        let scope_label = row().gap(px(6.)).child(label("표지 설정", 12., 400., c.ink))
            .child(title_hint(scope.id("art-scope-hint"), hint, c));
        let mut options = row().flex_1().min_w_0().gap_x(px(gap)).gap_y(px(6.)).flex_wrap().justify_end()
            .child(self.tool_control_label(scope_label, ("tool-choice", 6usize), cx))
            .child(title_hint(method.id("art-method-hint"), mode_hint, c));
        let mut checks = row().flex_none().gap(px(10.));
        for (i, (show, name, selected, hint)) in [
            (t.capability.backup, "원본 백업", t.options.backup, "백업은 원본 파일 옆 bak 폴더에 보관합니다."),
            (t.capability.renumber, "파일명 연속 번호", t.options.renumber, "읽는 순서를 유지하며 이미지 파일을 압축 최상위에 0000, 0001…의 연속 번호로 저장합니다. 이미지 외 파일은 유지합니다."),
        ].into_iter().enumerate() {
            if !show { continue; }
            let check = row().gap(px(6.)).when(enabled, |n| n.group("checkbox-label"))
                .child(style::native_checkbox(interface::size(15.), selected, c)).child(label(name, 12., 400., c.ink));
            if enabled {
                checks = checks.child(title_hint(click(check, ("art-switch", i), cx, move |s, _, _| {
                    let o = &mut s.work.tools.covers.options;
                    if i == 0 { o.backup = !o.backup; } else { o.renumber = !o.renumber; }
                }), hint, c));
            } else {
                checks = checks.child(check.opacity(0.55));
            }
        }
        if t.capability.backup || t.capability.renumber { options = options.child(checks); }
        row().flex_none().w_full().gap(px(6.)).px(px(if layout.compact { 6. } else { 12. }))
            .py(px(if layout.compact { 6. } else { 10. })).border_b_1().border_color(rgb(c.line))
            .child(left).child(options)
    }
}
