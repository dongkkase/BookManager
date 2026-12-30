//! Only a normalized provider address crosses into an on-demand video surface.
use super::*;
use std::{cell::Cell, sync::Arc};
use crate::writer::Node;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use self::windows as platform;

pub(in crate::manuscript) struct Player {
    at: usize,
    node: Arc<Node>,
    visible: Cell<bool>,
    surface: platform::Surface,
}

#[cfg(any(target_os = "macos", windows))]
const ORIGIN: &str = "https://com.bookmanager.native/";

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::{Bounds, Pixels, Window};

    pub(super) enum Surface {}

    impl Surface {
        pub(super) fn new(_: &Window, _: &str) -> Option<Self> { None }
        pub(super) fn ready(&self, _: &Window) -> bool { match *self {} }
        pub(super) fn place(&self, _: Bounds<Pixels>, _: Bounds<Pixels>, _: &Window) { match *self {} }
        pub(super) fn hide(&self) { match *self {} }
    }
}

// No project HTML, user-supplied title, storage, native bridge or popups.
// The frame may run its own controls but cannot navigate the enclosing page.
fn player_page(url: &str, offline: bool) -> String {
    let frame = if offline {
        String::new()
    } else {
        let src = url.replace('&', "&amp;");
        let title = if src.starts_with("https://player.vimeo.com/") { "Vimeo" } else { "YouTube" };
        format!(r#"<iframe title="{title}" src="{src}" sandbox="allow-scripts allow-same-origin allow-presentation" allow="encrypted-media; fullscreen; picture-in-picture" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>"#)
    };
    format!(r#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; frame-src https://www.youtube-nocookie.com https://player.vimeo.com">
<style>html,body,iframe{{margin:0;width:100%;height:100%;border:0;overflow:hidden;background:#101214}}</style>{frame}"#)
}

fn embed_url(input: &str) -> Option<String> {
    let url = crate::writer::video(input)?;
    if let Some(rest) = url.strip_prefix("https://vimeo.com/") {
        let (id, hash) = rest.split_once('/').unwrap_or((rest, ""));
        let mut embed = format!("https://player.vimeo.com/video/{id}?dnt=1");
        if !hash.is_empty() { embed.push_str("&h="); embed.push_str(hash); }
        return Some(embed);
    }
    let rest = url.strip_prefix("https://www.youtube.com/watch?v=")?;
    let (id, start) = rest.split_once("&t=").unwrap_or((rest, ""));
    let mut embed = format!("https://www.youtube-nocookie.com/embed/{id}?playsinline=1");
    if !start.is_empty() { embed.push_str("&start="); embed.push_str(start); }
    Some(embed)
}

impl Manuscript {
    fn player(&self) -> Option<&Player> {
        self.navigation.as_ref()?.player.as_ref()
    }

    pub(crate) fn video_playing(&self) -> bool {
        self.player().is_some()
    }

    pub(in crate::manuscript) fn video_at(&self, at: usize) -> bool {
        self.player().is_some_and(|v| v.at == at)
    }

    pub(crate) fn stop_video(&mut self) {
        if let Some(nav) = &mut self.navigation { nav.player.take(); }
    }

    pub(in crate::manuscript) fn check_video_source(&mut self, page: &paper::Page) {
        let Some(player) = self.navigation.as_mut().and_then(|nav| nav.player.as_mut()) else { return; };
        if let Some(row) = page.flow.rows.iter().find(|row| Arc::ptr_eq(&row.node, &player.node)) {
            player.at = row.start;
        } else {
            self.stop_video();
        }
    }

    pub(crate) fn toggle_video(&mut self, at: usize, offline: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.locked || self.navigation.is_none() { return false; }
        let closing = self.video_at(at);
        self.stop_video();
        cx.notify();
        if closing { return true; }
        let Some(page) = &self.page else { return false; };
        let row = page.flow.row(at);
        if row.start != at || row.node.kind != "media" { return false; }
        let Some(url) = embed_url(row.node.attr("url")) else { return false; };
        let Some(surface) = platform::Surface::new(w, &player_page(&url, offline)) else { return false; };
        let player = Player { at, node: row.node.clone(), visible: Cell::new(true), surface };
        self.navigation.as_mut().unwrap().player = Some(player);
        self.jump = Jump::None;
        true
    }

    pub(crate) fn update_video(&self, show: bool, w: &Window) -> bool {
        let Some(player) = self.player() else { return true; };
        if !show && player.visible.replace(false) { player.surface.hide(); }
        player.visible.set(show);
        player.surface.ready(w)
    }

    pub(in crate::manuscript) fn position_video(&self, layout: &Layout, w: &Window) {
        let Some(player) = self.player().filter(|p| p.visible.get()) else { return; };
        if let Some((_, area, contents)) = layout.movies().find(|(range, _, _)| range.start == player.at)
            && let Some(frame) = contents.frame {
            let full = Bounds::new(area.origin + frame.origin, frame.size);
            let clip = full.intersect(&layout.bounds);
            if clip.size.width > px(0.) && clip.size.height > px(0.) {
                player.surface.place(full, clip, w);
                return;
            }
        }
        player.surface.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_media_is_inert_during_offline_checks() {
        let source = embed_url("https://youtu.be/abcdefghijk?t=12").unwrap();
        let blank = player_page(&source, true);
        assert!(!blank.contains("<iframe"));
        assert!(!blank.contains("abcdefghijk"));
        let live = player_page(&source, false);
        assert_eq!(live.matches("<iframe").count(), 1);
        assert!(live.contains("playsinline=1&amp;start=12"));
        assert!(live.contains("default-src 'none'"));
        assert!(live.contains("sandbox="));
        assert!(!live.contains("allow-popups"));
        assert!(!live.contains("allow-top-navigation"));
    }

    #[test]
    fn only_identifiers_and_offsets_reach_embedded_media() {
        assert_eq!(embed_url("https://youtu.be/abcdefghijk?t=1m5s&tracking=1").unwrap(),
            "https://www.youtube-nocookie.com/embed/abcdefghijk?playsinline=1&start=65");
        assert_eq!(embed_url("https://vimeo.com/120340/aa34b20efe").unwrap(),
            "https://player.vimeo.com/video/120340?dnt=1&h=aa34b20efe");
        for invalid in ["data:text/html,test", "https://vimeo.com.example.org/12", "https://vimeo.com/14?h=\"><", "https://example.org/"] {
            assert!(embed_url(invalid).is_none());
        }
    }
}
