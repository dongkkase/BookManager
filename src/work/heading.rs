//! Use the workspace tabs themselves as drag targets, including in compact layouts.
use super::*;
use crate::shell::BarButton;

impl Tab {
    pub(crate) fn full_caption(self) -> &'static str {
        match self {
            Self::Organizer => "압축 파일 구조 정리(평탄화)",
            Self::Releases => ["업데이트 및 릴리즈 노트", "Updates & Release Notes", "アップデート & リリースノート"][interface::current()],
            _ => self.caption(),
        }
    }

    pub(crate) fn caption(self) -> &'static str {
        match self {
            Self::Folder => interface::folder_section(),
            Self::Organizer => "압축 파일 구조 정리",
            Self::Metadata => "메타데이터 관리",
            _ => self.name(),
        }
    }
}

fn entries() -> impl Iterator<Item = (usize, Tab)> {
    ORDER.into_iter().enumerate().filter(|(_, t)| t.available())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Strip { Full, Icons }

// The two workspace breakpoints hide the name, then size the brand to its
// contents. Only wide headers reserve a column aligned with the sidebar.
fn brand_width(width: f32, sidebar: f32, em: f32) -> Option<f32> {
    let inner = width - 2. * 18.;
    if inner <= 512. + 49. * em {
        None
    } else if inner <= 680. + 51. * em {
        Some(0.)
    } else {
        Some(26. + (sidebar - 29.).clamp(182., 222.))
    }
}

fn named_brand_width(width: f32, wordmark: f32, toggle: Option<f32>) -> f32 {
    let home = 26. + 7. + wordmark;
    let controls = toggle.map_or(0., |hit| 8. + hit);
    width.max(18. + home + controls + 8.)
}

fn strip_mode(room: f32, em: f32, japanese: bool, labels: f32, count: f32) -> (Strip, f32, f32) {
    // Reserve every 15px icon before distributing space to captions. At
    // 1280px the Korean labels still fit with narrower horizontal padding.
    let compact = if japanese { 165. + 49. * em } else { 180. + 40. * em };
    let inset = ((room - labels) / count - 15. - 4.) * 0.5;
    if room <= compact || inset < 4. {
        (Strip::Icons, 10., 4.)
    } else if room <= 340. + 52. * em || inset < 5. {
        (Strip::Full, inset.min(5.), 4.)
    } else {
        (Strip::Full, 0., 5.)
    }
}

impl Desk {
    pub(crate) fn brand_home(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Menu::None && !self.transfer_locked() {
            self.go(Route::Dashboard, w, cx);
        }
    }

    pub(crate) fn work_tabs(&self, w: &Window, cx: &Context<Self>) -> (Div, f32, Option<Div>) {
        let c = self.c;
        let em = interface::size(13.);
        let hit = header_hit();
        let folder = self.work.folder();
        let brand = brand_width(self.width, crate::sidebar::visible_width(self.sidebar, self.width), em);
        let named = brand.is_some();
        let wordmark = brand.map(|_| {
            let font = Lettering { size: interface::size(17.), weight: 650., spacing: -0.025, ink: c.ink };
            if self.titlebar > px(0.) { font.shape(interface::tr("내 서재"), w) }
            else { Lettering { spacing: -0.045, ..font }.system(crate::titlebar::NAME, w) }
        });
        let brand = if let (Some(column), Some(mark)) = (brand, &wordmark) {
            named_brand_width(column, f32::from(mark.width), folder.then_some(hit))
        } else if folder { 60. + hit } else { 52. };
        let command = 41. + if named { 7. + caption_width(w, "전체 메뉴", 12., 580.) } else { 0. };
        let utilities = (hit + 3.) * if folder { 6. } else { 5. } + 18. + command;
        let room = (self.width - brand - utilities - 8.).max(0.);
        let unread = self.unread_release_date();
        let size = interface::size(12.);
        let captions: Vec<_> = entries().map(|(i, tab)| {
            let active = tab == self.work.tab;
            let (ink, bg) = if self.dragging_over_tab(tab) { (c.accent, rgb(c.tint)) }
                else if active { (c.accent, rgba(0)) }
                else { self.bar_colors(BarButton::Tab(i), false) };
            let font = Lettering { size, weight: if active {700.} else {560.}, spacing: -0.010 * em / size, ink };
            (i, tab, font.shape(interface::tr(tab.caption()), w), ink, bg)
        }).collect();
        let labels = captions.iter().map(|(_, _, text, ..)| f32::from(text.width)).sum::<f32>()
            + if unread.is_some() { 11. } else { 0. };
        let count = captions.len() as f32;
        let (mode, mut inset, gap) = strip_mode(room, em, interface::current() == interface::language("ja"), labels, count);
        if inset == 0. {
            inset = (self.width * 0.007).clamp(7., 13.).min(((room - labels) / count - 20.) / 2.);
        } else if mode == Strip::Icons {
            inset = inset.min(((room - 58.) / count - 15.) / 2.).max(2.);
        }
        let max_active = (room - count * (15. + inset * 2.) - gap - 12.).max(0.);
        let mut tabs = row().h_full().flex_1().min_w_0().mr(px(8.)).overflow_hidden();
        for (i, tab, text, ink, bg) in captions {
            let active = tab == self.work.tab;
            let show = mode != Strip::Icons || active;
            let item = center().relative().bg(bg).gap(px(gap)).px(px(inset)).flex_none().h_full()
                .child(icon(tab.icon(), 15., ink))
                .when(show, |n| {
                    if mode == Strip::Icons && text.width > px(max_active) {
                        n.child(line(tab.caption(), 12., 700., ink).max_w(px(max_active)))
                    } else {
                        n.child(shaped_caption(text, size * 1.4))
                    }
                })
                .when(tab == Tab::Releases && unread.is_some(), |n| n.child(dot(6., c.danger)))
                .when(active, |n| n.child(div().absolute().bottom_0().left(px(9.)).right(px(9.)).h(px(2.)).bg(rgb(c.accent))));
            // A catalog link disappears on navigation. Resume Tab on either
            // side of the active tab without outlining or activating it.
            #[cfg(feature = "visual-checks")]
            let item = {
                let bounds = self.work.transfer.tab_icons[i].clone();
                item.on_children_prepainted(move |children, _, _| bounds.set(children.first().copied()))
            };
            let node = self.tab_target(item, tab, i, cx)
                .when(active && tab != Tab::Tools && self.work.from_catalog.is_focused(w), |n| n.track_focus(&self.work.from_catalog));
            let tip = match (tab, unread) {
                (Tab::Releases, Some(date)) => interface::translated!("새 업데이트 · {}", date),
                _ => interface::tr(tab.full_caption()).to_owned(),
            };
            tabs = tabs.child(explain(self.bar_button(node, BarButton::Tab(i), cx), tip, c));
        }
        (tabs, brand, wordmark.map(|mark| shaped_caption(mark, interface::size(17.) * 1.15)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Strip, Tab, entries, strip_mode};

    #[test]
    fn only_workspace_tabs_have_a_header_and_drag_slot() {
        let order = entries().map(|(i, t)| (i, t.id(), t.icon())).collect::<Vec<_>>();
        assert_eq!(order, [
            (0, "folder", "Folders"), (1, "organizer", "FileArchive"), (2, "renamer", "FilePenLine"),
            (3, "metadata", "Tags"), (4, "tools", "Wrench"), (5, "sharing", "Server"), (6, "releases", "History"),
        ]);
        assert_eq!(Tab::resolve("tools", Some(5)), Tab::Tools);
        assert_eq!(Tab::resolve("", Some(4)), Tab::Sharing);
        assert_eq!(Tab::resolve("5", None), Tab::Releases);
    }

    #[test]
    fn header_tracks_the_visible_strip_and_the_effective_font_size() {
        for (room, mode) in [(1100., Strip::Full), (879., Strip::Full), (820., Strip::Full), (680., Strip::Icons)] {
            assert_eq!(strip_mode(room, 13., false, 482., 7.).0, mode);
        }
        assert_eq!(strip_mode(780., 13., true, 480., 7.).0, Strip::Icons);
        assert_eq!(strip_mode(900., 13., false, 720., 7.).0, Strip::Icons);
        let (mode, inset, gap) = strip_mode(750., 13., false, 555., 7.);
        assert_eq!(mode, Strip::Full);
        assert!(inset >= 4. && 555. + (15. + gap + inset * 2.) * 7. <= 750.);
        assert_eq!(super::brand_width(1440., 520., 13.), Some(248.));
        assert_eq!(super::brand_width(1280., 224., 17.), None);
        assert_eq!(super::brand_width(1920., 220., 13.), Some(217.));
        let default_window = super::brand_width(1280., 256., 13.).unwrap();
        assert_eq!(default_window, 0.);
        assert_eq!(super::named_brand_width(default_window, 116., Some(30.)), 213.);
        assert_eq!(super::named_brand_width(default_window, 116., None), 175.);
        assert_eq!(super::named_brand_width(248., 116., Some(30.)), 248.);
    }
}
