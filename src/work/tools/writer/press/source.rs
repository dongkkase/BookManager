use super::*;
use crate::manuscript::CodeState;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Target {
    Common,
    Chapter(String),
}

#[derive(Default)]
pub(super) struct Styles {
    pub(super) local: Option<bool>,
    active: Option<Target>,
    saved: HashMap<Target, CodeState>,
    last_edit: Option<Instant>,
    pub(super) applied: bool,
}

impl Editor {
    pub(in crate::work::tools::writer) fn writer_css_tab(&self) -> Option<bool> {
        self.press.source.and(self.press.styles.local)
    }

    pub(in crate::work::tools::writer) fn preset_applied(&mut self) {
        self.press.styles.applied = true;
    }

    pub(in crate::work::tools::writer) fn load_style(&mut self, local: bool, w: &mut Window, cx: &mut Context<Desk>) {
        let Some(s) = &self.session else { return; };
        let styles = &mut self.press.styles;
        let (target, value) = if local {
            (Target::Chapter(s.current().id.clone()), s.current().css.as_str())
        } else {
            (Target::Common, s.project().common_css.as_str())
        };
        if styles.active.as_ref() != Some(&target) {
            let saved = styles.saved.remove(&target);
            let previous = self.css.update(cx, |m, cx| m.switch_css(value, saved, w, cx));
            if let Some(key) = styles.active.replace(target) { styles.saved.insert(key, previous); }
            styles.last_edit = None;
        } else if self.css.read(cx).text() != value {
            // A structure undo can replace the selected chapter while keeping its ID.
            self.css.update(cx, |m, cx| m.load(ropey::Rope::from_str(value), 0..0, w, cx));
            styles.last_edit = None;
        }
        self.press.source = Some((s.i, s.project().revision));
    }
}

impl Desk {
    pub(in crate::work::tools::writer) fn commit_source(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.studio().writer_css_tab().is_some() && self.studio().css.read(cx).composing() {
            self.studio().css.update(cx, |m, cx| m.unmark_text(w, cx));
            self.css_signal(&Signal::Committed, cx);
        }
    }

    pub(in crate::work::tools::writer) fn source_tab(&mut self, css: Option<bool>, w: &mut Window, cx: &mut Context<Self>) {
        self.commit_source(w, cx);
        let t = self.studio_mut();
        if t.session.is_none() || t.body.read(cx).composing() { return; }
        if t.device.open { t.device.close(w, cx); }
        t.press.refresh = None;
        t.press.styles.local = css;
        t.press.styles.applied = false;
        t.press.styles.last_edit = None;
        if let Some(local) = css {
            t.load_style(local, w, cx);
            t.css.focus_handle(cx).focus(w, cx);
            cx.notify();
        } else {
            self.load_source(w, cx);
        }
    }

    pub(in crate::work::tools::writer) fn css_signal(&mut self, event: &Signal, cx: &mut Context<Self>) {
        if self.work.tools.current != Tool::Writer { return; }
        let t = self.studio_mut();
        let Some(local) = t.writer_css_tab() else { return; };
        let Some(s) = &mut t.session else { return; };
        if matches!(event, Signal::Limit) {
            self.message("CSS는 100,000자까지 사용할 수 있습니다.", cx);
            return;
        }
        let pane = t.css.read(cx);
        if !matches!(event, Signal::Edited(_) | Signal::Committed) || pane.composing() { return; }
        let scope = if local {
            let Some(Target::Chapter(id)) = &t.press.styles.active else { return; };
            if id != &s.current().id { return; }
            Scope::Css(Some(id.clone()))
        } else { Scope::Css(None) };
        let old = if local { &s.current().css } else { &s.project().common_css };
        if pane.text() == old.as_str() { return; }
        let next = pane.text().to_string();
        let range = t.body.read(cx).range();
        let before = SavedPoint::capture(&scope, s.project(), s.i, range.clone());
        if local { s.update().css = next; } else { s.work.book.project.common_css = next; }
        s.bump();
        let after = SavedPoint::capture(&scope, s.project(), s.i, range);
        let styles = &mut t.press.styles;
        let typing = matches!(event, Signal::Edited(e) if e.added + e.removed <= 4);
        let join = typing && styles.last_edit.is_some_and(|time| time.elapsed() < Duration::from_millis(650));
        styles.last_edit = typing.then(Instant::now);
        s.history.push(scope, before, after, join);
        s.last_type = None;
        t.press.source = Some((s.i, s.project().revision));
        t.changed();
        cx.notify();
    }
}
