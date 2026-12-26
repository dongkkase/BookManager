use super::{Layouts, Preset, normalize};
use crate::*;
use unicode_normalization::UnicodeNormalization;

impl Layouts {
    fn preset(&self, b: &Browser) -> Preset {
        Preset { columns: self.columns.clone(), sort_key: b.sort.key().into(),
            sort_order: if b.descending { "desc" } else { "asc" }.into(), group_key: b.group.key().into() }
    }

    fn named_edit(&mut self, previous: Option<&str>, name: &str, preset: Preset) -> Result<(), &'static str> {
        let name: String = name.trim().nfc().collect();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return Err("레이아웃 이름을 1~100자로 입력하세요.");
        }
        if self.named.keys().any(|n| Some(n.as_str()) != previous && n.to_lowercase() == name.to_lowercase()) {
            return Err("같은 이름의 레이아웃이 있습니다.");
        }
        if previous.is_none() && self.named.len() >= 128 { return Err("최대 128개까지 저장할 수 있습니다."); }
        if let Some(old) = previous { self.named.remove(old); }
        self.named.insert(name, preset);
        Ok(())
    }
}

impl Desk {
    pub fn edit_layout(&mut self, name: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Columns { self.table.draft = self.table.saved.clone(); }
        self.menu = Menu::Columns;
        self.form_error = None;
        self.table.removing = None;
        self.table.editing = name.map(String::from);
        if let Some(preset) = name.and_then(|n| self.table.draft.named.get(n)) {
            self.table.draft.columns.clone_from(&preset.columns);
        }
        self.layout_name.update(cx, |t,cx| t.replace_selection(name.unwrap_or_default(), w, cx));
        self.focus.focus(w, cx);
        cx.notify();
    }

    fn use_preset(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.table.draft.named.get(key) else { return };
        self.browser.sort = if p.sort_key == "activity" && self.browser.route.activity_sort() { Sort::Activity }
            else { Sort::from_key(&p.sort_key) };
        self.browser.descending = p.sort_order == "desc";
        self.browser.group = Group::from_key(&p.group_key);
        self.browser.folded.clear();
        self.table.draft.columns.clone_from(&p.columns);
        self.commit_columns(w, cx);
    }

    fn commit_columns(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.table.saved = self.table.draft.clone();
        self.table.offset = 0.;
        self.persist_layout();
        self.menu = Menu::None;
        let current: HashSet<_> = self.browser.selection.indices.iter()
            .filter_map(|&i| self.browser.entries.get(i).copied()).collect();
        let active = self.browser.selection.active.and_then(|ix| self.browser.entries.get(ix)).copied();
        self.refresh(w,cx);
        let cursor = active.and_then(|e| self.browser.entries.iter().position(|v| *v == e));
        let indices = self.browser.entries.iter().enumerate()
            .filter_map(|(i,e)| current.contains(e).then_some(i)).collect();
        self.browser.selection = Selection::from_indices(indices, cursor, &self.browser.entries, &self.lib);
        if let Some(ix) = cursor { self.reveal(ix, ScrollStrategy::Center); }
        self.message("열 순서와 표시 설정을 적용했습니다.", cx);
    }

    pub fn apply_layout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu != Menu::Columns { return; }
        if !self.table.draft.columns.iter().any(|c| c.visible) {
            self.form_error = Some("표시할 열을 하나 이상 선택하세요.".into());
            cx.notify();
            return;
        }
        let name = self.layout_name.read(cx).content.trim();
        let old = self.table.editing.as_deref();
        if !name.is_empty() || old.is_some() {
            let mut preset = self.table.draft.preset(&self.browser);
            if let Some(previous) = old.and_then(|n| self.table.draft.named.get(n)) {
                preset.group_key.clone_from(&previous.group_key);
                preset.sort_key.clone_from(&previous.sort_key);
                preset.sort_order.clone_from(&previous.sort_order);
            }
            if let Err(e) = self.table.draft.named_edit(old, name, preset) {
                self.form_error = Some(e.into());
                cx.notify();
                return;
            }
        }
        self.commit_columns(w,cx);
    }

    pub fn layout_options(&self, cx: &Context<Self>) -> Div {
        let c = self.c;
        let draft = &self.table.draft;
        let mut body = col().w_full().flex_none().gap(px(7.)).px(px(8.));
        let mut saved = col().id("saved-layouts").max_h(px(94.)).overflow_y_scroll();
        for (idx, name) in draft.named.keys().enumerate() {
            let (apply, edit, remove) = (name.clone(),name.clone(),name.clone());
            let confirm = self.table.removing.as_ref() == Some(name);
            saved = saved.child(row().w_full().h(px(31.)).gap(px(5.)).flex_none()
                .child(icon("Layers", 14.,c.accent))
                .child(div().flex_1().min_w_0().child(line(name.clone(), 12.,610.,c.ink)))
                .child(button(chip("Check", "적용",c), ("apply-preset",idx), c,cx, move |s,w,cx| s.use_preset(&apply,w,cx)))
                .child(button(chip("Pencil", "편집",c), ("edit-preset",idx), c,cx, move |s,w,cx| s.edit_layout(Some(&edit),w,cx)))
                .child(button(chip("Trash2", if confirm { "삭제 확인" } else { "삭제" }, c),
                    ("remove-preset",idx),c,cx, move |s,w,cx| {
                        if confirm {
                            s.table.draft.named.remove(&remove);
                            s.table.removing = None;
                            if s.table.editing.as_ref() == Some(&remove) { s.edit_layout(None,w,cx); }
                        } else { s.table.removing = Some(remove.clone()); }
                    })));
        }
        if !draft.named.is_empty() { body = body.child(saved).child(hairline(c.line)); }
        body = body.child(row().w_full().gap(px(7.))
            .child(label(if self.table.editing.is_some() { "이름 변경" } else { "이름으로 저장" },12.,620.,c.muted))
            .child(row().flex_1().min_w_0().bg(rgb(c.soft)).p(px(9.)).rounded(px(6.)).child(self.layout_name.clone()))
            .when(self.table.editing.is_some(), |n| n.child(button(chip("Plus", "새로 만들기", c),
                "add-preset",c,cx,|s,w,cx| s.edit_layout(None,w,cx)))));
        let mut list = col().w_full().id("layout-fields").track_scroll(&self.keys.inner).h(px((self.height - 413.).clamp(127., 330.))).overflow_y_scroll();
        for (i,column) in draft.columns.iter().enumerate() {
            let mut field = row().w_full().flex_none().h(px(35.)).border_b_1().border_color(rgb(c.line))
                .child(button(row().w(px(185.)).h(px(30.)).gap(px(9.)).rounded(px(5.)).pl(px(8.))
                    .child(icon(if column.visible { "SquareCheck" } else { "Square" },15.,
                        if column.visible { c.accent } else { c.muted }))
                    .child(label(super::table::heading(column.index()),12.,570.,c.ink)),
                    ("toggle-column", i),c,cx,move |s,_,_| {
                        let col = &mut s.table.draft.columns[i];
                        col.visible = !col.visible;
                    })).child(grow());
            for (j,(name,delta)) in [("Minus",-10),("Plus",10)].into_iter().enumerate() {
                if j == 1 { field = field.child(center().w(px(54.)).child(label(format!("{} px",column.width),11.,550.,c.muted))); }
                field = field.child(button(square(name,c),("column-step", i*2+j),c,cx,move |s,_,_| {
                    let col = &mut s.table.draft.columns[i];
                    col.width = (i32::from(col.width)+delta).clamp(40,600) as u16;
                }));
            }
            field = field.child(rule(c.line,17.).mx(px(9.)));
            for (j,(name,delta)) in [("ChevronUp",-1),("ChevronDown",1)].into_iter().enumerate() {
                let dest = i.saturating_add_signed(delta).min(draft.columns.len()-1);
                field = field.child(button(square(name,c).when(dest == i, |n| n.opacity(0.3)),
                    ("column-move", i*2+j),c,cx,move |s,_,_| s.table.draft.columns.swap(i,dest)));
            }
            list = list.child(field);
        }
        body.child(label(self.form_error.clone().unwrap_or_else(||
            "이름을 비우면 현재 열만 바뀝니다. 저장한 레이아웃에는 정렬과 그룹 기준도 포함됩니다.".into()),11.5,530.,c.muted))
            .child(list).child(row().w_full().gap(px(8.)).pt(px(4.))
                .child(button(chip("RotateCcw","기본 열 복원",c),"default-fields",c,cx,
                    |s,_,_| s.table.draft.columns = normalize(&serde_json::Value::Null)))
                .child(grow())
                .child(button(chip("X","취소",c),"cancel-layout",c,cx,|s,_,_| s.menu=Menu::None))
                .child(button(chip("Save","저장 및 적용",c),"apply-layout",c,cx,Self::apply_layout)))
    }
}

#[cfg(test)]
mod tests {
    use super::Layouts;
    use crate::{Browser, Group, Sort};
    #[test]
    fn named_edits_preserve_hidden_columns_order_and_independence() {
        let mut a = Layouts::default();
        a.columns.swap(2,8);
        a.columns[6].visible = false;
        let b = Browser { group: Group::AuthorSeries, sort: Sort::Column(10), ..Default::default() };
        let before = a.preset(&b);
        a.named_edit(None,"공부",before.clone()).unwrap();
        a.columns[6].visible = true;
        assert!(a.named_edit(None,"공부",a.preset(&b)).is_err());
        a.named_edit(Some("공부"),"전공",before.clone()).unwrap();
        assert_eq!(a.named["전공"], before);
        assert_eq!(Group::from_key(&before.group_key), b.group);
        assert_eq!(Sort::from_key(&before.sort_key), b.sort);
        assert_ne!(a.columns[6].visible, before.columns[6].visible);
    }
}
