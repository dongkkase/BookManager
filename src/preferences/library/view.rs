use super::*;
use super::super::{form::fieldset,view::{caption_line,help}};
use order::{Group,Slot};

fn legend(title: &'static str, c: Colors, w: &Window) -> Div {
    let style = Lettering { size: interface::size(13.), weight: interface::list_weight(700.), spacing: -0.015, ink: c.ink };
    shaped_caption(style.shape(interface::tr(title), w), leading(style.size, 1.5))
}

fn setup_hint(c: Colors, ready: bool, width: f32, w: &Window) -> Div {
    let gold = 0xc4a46c;
    let (symbol, step, title, hint) = if ready {
        ("Check", "2 / 2 · 저장하고 시작", "라이브러리를 저장할 준비가 되었습니다",
            "선택한 폴더를 확인한 뒤 저장하고 시작을 눌러 주세요. 책 목록과 표지는 자동으로 준비합니다.")
    } else {
        ("FolderPlus", "1 / 2 · 폴더 선택", "책이 있는 폴더를 알려 주세요",
            "아래에서 책 폴더를 선택하세요. 하위 폴더에 있는 책도 함께 찾습니다.")
    };
    let copy_width = (width - 2. * 21. - 40. - 16.).max(1.);
    let copy = |value, size, weight, ink, ratio| {
        let style = Lettering::listing(size, weight, ink);
        let lines = style.settings_lines(interface::tr(value), px(copy_width), px(0.), w);
        shaped_paragraph(lines, copy_width, leading(style.size, ratio))
    };
    row().w_full().items_start().flex_none().gap(px(16.)).p(px(20.)).rounded(px(12.))
        .border_1().border_color(rgb(mix(c.card,gold,0.32))).bg(rgb(mix(c.card,gold,0.07)))
        .child(center().size(px(40.)).rounded(px(12.)).flex_none().bg(rgb(mix(c.card,gold,0.21)))
            .child(icon(symbol,20.,mix(c.ink,gold,0.7))))
        .child(col().flex_1().min_w_0()
            .child(copy(step, 11., 600., mix(c.ink, gold, 0.6), 1.65).mb(px(5.)))
            .child(copy(title, 13., 700., c.ink, 1.5))
            .child(copy(hint, 12., 400., c.muted, 1.65).mt(px(8.))))
}

#[derive(Clone)]
pub(super) struct FolderDrag {
    index: usize,
    width: Pixels,
    grab: Point<Pixels>,
    revision:u64,
    path:PathBuf,
    whole:bool,
    title:String,
    colors:Colors,
}

const CONTROL: f32 = 28.;

fn entry_content_height() -> f32 {
    (interface::size(12.) + interface::size(11.)) * 1.25 + 2.
}

fn entry_height(last: bool) -> f32 {
    (entry_content_height() + if last { 12. } else { 13. }).max(46.)
}

impl Part {
    // Tab reveals just the focused button, even when the top or bottom
    // padding of its row stays outside the scrolling panel.
    pub(super) fn focus_bounds(self, mut bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let height = match self {
            Self::Group | Self::Grip | Self::Remove => CONTROL,
            Self::Name => entry_content_height(),
            Self::Preview => return bounds,
        };
        let space = (bounds.size.height - px(height)).max(px(0.));
        bounds.origin.y += (space * 0.5).floor();
        bounds.size.height -= space;
        bounds
    }
}

fn entry_content(title: String, path: String, c: Colors) -> Div {
    row().relative().flex_1().min_w_0().gap(px(8.)).rounded(px(6.))
        .child(icon("Folder",16.,c.ink))
        .child(col().flex_1().min_w_0().gap(px(2.))
            .child(caption_line(title,12.,600.,c.ink,interface::size(12.) * 1.25))
            .child(caption_line(path,11.,400.,c.muted,interface::size(11.) * 1.25)))
}

impl Render for FolderDrag {
    fn render(&mut self,_:&mut Window,_:&mut Context<Self>)->impl IntoElement {
        let c = self.colors;
        let height = if self.whole { 35. } else { entry_height(false) };
        let grip = center().w(px(24.)).h(px(CONTROL)).flex_none().child(icon("GripVerticalOutline",15.,c.muted));
        // Match setDragImage's anchor at the grip, regardless of where the mouse first moved.
        let preview = row().relative().left(self.grab.x - px(12.)).top(self.grab.y - px(height * 0.5))
            .w(self.width).h(px(height)).gap(px(6.)).pr(px(6.)).border_b_1().border_color(rgb(c.line))
            .opacity(0.65);
        if self.whole {
            preview.pl(px(6.)).bg(rgb(c.panel)).child(grip).child(line(self.title.clone(),11.,600.,c.muted))
        } else {
            preview.pl(px(24.)).bg(rgb(c.card)).child(grip)
                .child(entry_content(self.title.clone(), self.path.to_string_lossy().into_owned(), c))
                .child(center().size(px(CONTROL)).rounded(px(4.)).flex_none().border_1().border_color(rgb(c.line))
                    .child(icon("Trash2Outline",14.,c.danger)))
        }
    }
}

impl State {
    fn dragging(&self, cx: &App) -> Option<Entity<FolderDrag>> {
        if !cx.has_active_drag() { return None; }
        let drag = self.lifted.as_ref()?.upgrade()?;
        let source = drag.read(cx);
        if self.rows.get(source.index)?.path != source.path { return None; }
        Some(drag)
    }
}

#[derive(Clone, Copy)]
struct FolderTarget {
    slot: Slot,
    index: usize,
    first: usize,
    last: usize,
}

impl FolderTarget {
    // A group drop uses the midpoint of the entire section, including
    // its heading. An entry drop uses only the row under the pointer.
    fn span(self, whole: bool) -> (usize, usize) {
        if whole || self.slot == Slot::Ungrouped { (self.first, self.last) }
        else { (self.index, self.index) }
    }

    fn after(self, list: &ScrollHandle, whole: bool, pointer: Point<Pixels>) -> Option<bool> {
        let (first, last) = self.span(whole);
        let mut bounds = list.bounds_for_item(first)?;
        bounds.size.height = list.bounds_for_item(last)?.bottom() - bounds.top();
        bounds.origin += list.offset();
        bounds.contains(&pointer).then(|| pointer.y >= bounds.center().y)
    }

    fn mark(self, node: Div, state: &State, drag: &FolderDrag, pointer: Point<Pixels>, c: Colors) -> Div {
        let source = match self.slot {
            Slot::Entry(i) | Slot::Heading(i) if drag.whole => state.rows[i].group == state.rows[drag.index].group,
            Slot::Entry(i) => i == drag.index,
            _ => false,
        };
        if source { return node.opacity(0.45); }
        let Some(after) = self.after(&state.list, drag.whole, pointer) else { return node; };
        let (first, last) = self.span(drag.whole);
        if !drag.whole && !matches!(self.slot, Slot::Entry(_)) {
            let outline = div().absolute().inset_0().border_l_2().border_r_2().border_color(rgb(c.accent))
                .when(self.index == first, |n| n.border_t_2())
                .when(self.index == last, |n| n.border_b_2());
            return node.relative().when(first == self.index, |n| n.bg(rgb(c.tint))).child(outline);
        }
        let boundary = if after { last } else { first };
        if self.index != boundary { return node; }
        node.relative().child(div().absolute().left_0().right_0().h(px(2.)).bg(rgb(c.tint))
            .when(after, |n| n.bottom_0()).when(!after, |n| n.top_0()))
    }
}

impl Desk {
    fn folder_handle(&self,index:usize,whole:bool,cx:&Context<Self>)->Stateful<Div> {
        let c=self.c;
        let item=&self.prefs.folders.as_ref().unwrap().rows[index];
        let name=if !whole {item.title()}else if item.group.is_empty() {interface::tr("그룹 없음").into()}
            else {item.group.clone()};
        let owner = cx.weak_entity();
        let list = self.prefs.folders.as_ref().unwrap().list.clone();
        let drag = FolderDrag {
            index, revision: self.prefs.revision, path: item.path.clone(), whole, title: name,
            colors: c, width: px(0.), grab: Point::default(),
        };
        let id=if whole {"prefs-group-grip"}else{"prefs-entry-grip"};
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let part=if whole {Part::Group}else{Part::Grip};
        let focus=p.keyboard_nav && p.folder_cursor() && state.cursor==index && state.part==part;
        let hover=shell::BarButton::Preference(id,index);
        let (ink,bg)=self.bar_colors(hover,false);
        let handle=center().relative().w(px(24.)).h(px(CONTROL)).flex_none().rounded(px(4.)).cursor_grab()
            .when(focus,|n|n.child(visible_ring(c.accent,9.,5.)))
            .bg(bg).child(icon("GripVerticalOutline",15.,ink)).id((id,index))
            .on_mouse_down(MouseButton::Left,cx.listener(move|s,_,w,cx|{
                if let Some(state)=&mut s.prefs.folders {
                    state.finish_edit(cx);
                    state.cursor=index;
                    state.part=part;
                    s.prefs.focus=Focus::Body(1);
                    s.prefs.keyboard_nav=false;
                    s.focus.focus(w,cx);
                    cx.notify();
                }
            }))
            .on_click(|_,_,cx|cx.stop_propagation())
            .on_drag(drag, move |info, grab, w, cx| {
                let ghost = cx.new(|cx| {
                    cx.on_next_frame(w, |_, w, cx| { cx.set_active_drag_cursor_style(CursorStyle::ClosedHand, w); });
                    FolderDrag { width: list.bounds().size.width - px(2.), grab, ..info.clone() }
                });
                let _ = owner.update(cx, |s, _| {
                    if let Some(state) = &mut s.prefs.folders {
                        state.lifted = Some(ghost.downgrade());
                    }
                });
                ghost
            });
        title_hint(self.bar_button(handle,hover,cx),"드래그하거나 Alt + ↑/↓로 이동",c)
    }

    fn folder_target(&self, node: Div, target: FolderTarget, cx: &Context<Self>) -> Stateful<Div> {
        node.id(("prefs-folder-position",target.index))
            .on_drop(cx.listener(move |s, drag: &FolderDrag, w, cx| {
                cx.stop_propagation();
                if s.menu != Menu::Preferences || drag.revision != s.prefs.revision { return; }
                let Some(state) = s.prefs.folders.as_ref() else { return; };
                if state.rows.get(drag.index).is_none_or(|item| item.path != drag.path) { return; }
                let Some(below) = target.after(&state.list, drag.whole, w.mouse_position()) else { return; };
                s.move_preference_folder(drag.index, drag.whole, target.slot, below, w, cx);
            }))
    }

    fn preference_folder_list(&self,groups:&[Group],w:&Window,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let c=self.c;
        let guided=p.guiding_library();
        let (caption, ink) = if guided {
            (if state.rows.is_empty() { "책 폴더 선택" } else { "폴더 더 추가" }, c.muted)
        } else { ("추가", c.button) };
        let face = Lettering::workspace(12., 500., ink);
        let line_height = face.size * 1.25;
        let add = outline(c).h(px(header_hit().max(36.).max(line_height + 18.))).px(px(12.)).gap(px(6.)).rounded(px(6.))
            .bg(rgb(if guided { mix(c.card, c.gold, 0.1) } else { c.accent }))
            .border_color(rgb(if guided { c.gold } else { c.edge }))
            .child(icon("FolderPlus", 16., ink))
            .child(shaped_caption(face.shape(interface::tr(caption), w), line_height))
            .relative().when(p.keyboard_nav && p.focus == Focus::Body(0), |n| n.child(visible_ring(c.accent, 11., 5.)));
        let enabled=p.editing_folders();
        let title = Lettering::listing(12., 600., c.ink);
        let top = row().w_full().justify_between().gap(px(8.)).flex_none()
            .child(shaped_caption(title.shape(interface::tr("등록 폴더"), w), leading(title.size, 1.5)));
        let top=if enabled {
            top.child(self.preference_action_button(p.form.mark(add, 0), ("prefs-folder-add", 0),
                PrefAction::Folder(Action::Add), cx))
        }else{top.child(add.opacity(0.5))};
        // Keep the row bounds for drag targets and keyboard navigation. The page owns scrolling.
        let mut list=col().w_full().flex_none().min_h(px(if guided {112.}else{240.}))
            .border_1().border_color(rgb(c.line)).rounded(px(4.)).id("prefs-folders")
            .smooth_scroll(&state.list).overflow_hidden();
        let lifted = state.dragging(cx);
        let drag = lifted.as_ref().map(|entity| entity.read(cx)).filter(|drag| drag.revision == p.revision);
        let ungrouped = drag.is_some_and(|drag| !drag.whole) && !groups.iter().any(|g| g.name.is_empty());
        let place = |node: Div, slot, index, (first, last)| {
            let target = FolderTarget { slot, index, first, last };
            let node = if let Some(drag) = drag {
                target.mark(node, state, drag, w.mouse_position(), c)
            } else { node };
            self.folder_target(node, target, cx)
        };
        let mut index=0;
        let last = groups.last().filter(|_| !ungrouped).and_then(|g| g.rows.last());
        for group in groups {
            let span = (index, index + group.rows.len());
            let root=group.rows[0];
            let name=if group.name.is_empty(){interface::tr("그룹 없음").to_string()}else{group.name.clone()};
            let heading=row().w_full().min_h(px(35.)).flex_none().px(px(6.)).gap(px(6.)).bg(rgb(c.panel))
                .border_b_1().border_color(rgb(c.line)).child(self.folder_handle(root,true,cx))
                .child(title_hint(caption_line(name.clone(), 11., 600., c.muted, leading(interface::size(11.), 1.5))
                    .flex_1().id(("prefs-folder-group-name", root)), name, c));
            list=list.child(place(heading,Slot::Heading(root),index,span));
            index+=1;
            for &i in &group.rows {
                let item=&state.rows[i];
                let selected=state.active==Some(i);
                let focus=p.keyboard_nav && p.folder_cursor() && state.cursor==i;
                let path=item.path.to_string_lossy().into_owned();
                let target=shell::BarButton::Preference("folder-entry",i);
                let hover=self.bar_hover.amount(target);
                let trash=shell::BarButton::Preference("folder-remove",i);
                let content = entry_content(item.title(),path.clone(),c)
                    .when(focus && state.part==Part::Name,|n|n.child(visible_ring(c.accent,11.,5.)));
                let remove=center().relative().size(px(CONTROL)).rounded(px(4.)).flex_none().border_1()
                    .when(focus && state.part==Part::Remove,|n|n.child(visible_ring(c.accent,9.,5.)))
                    .border_color(rgb(c.line)).bg(rgb(mix(c.card,c.hover,self.bar_hover.amount(trash))))
                    .child(icon("Trash2Outline",14.,c.danger));
                let height = entry_height(last == Some(&i));
                let entry=row().cursor_pointer().flex_none().h(px(height)).w_full().gap(px(6.))
                    .pr(px(6.)).when(last!=Some(&i),|n|n.border_b_1())
                    .border_color(rgb(if selected {c.accent}else{mix(c.line,c.edge,hover)}))
                    .bg(rgb(if selected {c.tint}else{mix(c.card,c.hover,hover)}))
                    .child(div().w(px(2.)).flex_none().h_full().when(selected,|n|n.bg(rgb(c.accent))))
                    .child(div().pl(px(16.)).child(self.folder_handle(i,false,cx)))
                    .child(title_hint(click(content,("prefs-folder-row",i),cx,
                        move|s,w,cx|s.select_preference_folder(i,w,cx)),path,c))
                    .child(title_hint(self.bar_button(click(remove,("prefs-folder-remove",i),cx,
                        move|s,w,cx|s.remove_preference_folder(i,w,cx)),trash,cx),"삭제",c));
                let entry = place(entry,Slot::Entry(i),index,span)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.select_preference_folder(i,w,cx);
                    }));
                list=list.child(self.bar_button(entry,target,cx));
                index+=1;
            }
        }
        if groups.is_empty(){
            list=list.child(center().w_full().min_h(px(55.)).p(px(18.)).child(label("데이터 없음",13.,400.,c.muted)));
        } else if ungrouped {
            let span = (index, index + 1);
            let heading = row().w_full().min_h(px(35.)).flex_none().px(px(6.)).gap(px(6.)).bg(rgb(c.panel))
                .border_b_1().border_color(rgb(c.line))
                .child(center().w(px(24.)).h(px(CONTROL)).opacity(0.4).child(icon("GripVerticalOutline",15.,c.muted)))
                .child(line("그룹 없음",11.,600.,c.muted));
            let hint = row().w_full().flex_none().p(px(12.))
                .child(line("여기에 놓으면 그룹에서 제외됩니다.",11.,400.,c.muted));
            list = list.child(place(heading, Slot::Ungrouped, index, span))
                .child(place(hint, Slot::Ungrouped, index + 1, span));
        }
        col().w_full().gap(px(8.)).flex_none().child(top).child(list)
    }

    fn preference_folder_preview(&self,groups:&[Group],cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let state=p.folders.as_ref().unwrap();
        let header=row().w_full().flex_none().justify_between().px(px(6.)).pb(px(8.))
            .child(line("라이브러리",13.,700.,c.ink)).child(icon("ChevronDown",14.,c.ink));
        let mut list=col().flex_none().p(px(5.)).m(px(-5.))
            .id("prefs-folder-preview").smooth_scroll(&state.preview).overflow_hidden();
        for group in groups {
            if !group.name.is_empty() {
                let height = (interface::size(10.) * 1.45).round();
                list=list.child(line(group.name.clone(),10.,700.,c.muted).line_height(px(height))
                    .mx(px(9.)).mt(px(7.)).mb(px(3.)).flex_none());
            }
            for &i in &group.rows {
                let item=&state.rows[i];
                let selected=state.active==Some(i);
                let focus=p.keyboard_nav && p.folder_cursor() && state.cursor==i && state.part==Part::Preview;
                let target=shell::BarButton::Preference("folder-preview",i);
                let node=row().relative().w_full().flex_none().min_h(px(interface::size(24.).max(32.))).gap(px(8.))
                    .when(focus,|n|n.child(visible_ring(c.accent,0.,5.)))
                    .pl(px(if group.name.is_empty(){9.}else{15. + interface::size(11.) * 0.56})).pr(px(9.))
                    .border_l_2().border_color(if selected{rgb(c.accent)}else{rgba(0)})
                    .bg(if selected {rgb(c.tint)}else{self.bar_colors(target,false).1})
                    .child(icon("FolderOpen",17.,c.ink)).child(line(item.title(),11.,400.,c.ink).flex_1());
                let button = self.bar_button(click(node,("prefs-folder-example",i),cx,
                    move|s,w,cx|s.select_preference_folder(i,w,cx)),target,cx);
                list = list.child(title_hint(button, format!("{}\n{}", item.title(), item.path.display()), c));
            }
        }
        if groups.is_empty(){list=list.child(form::copy("라이브러리가 없습니다",c).px(px(9.)).py(px(20.)));}
        let canvas=col().w_full().flex_none().px(px(8.)).py(px(12.)).border_1().rounded(px(6.))
            .border_color(rgb(c.line)).child(header).child(list);
        col().w_full().flex_none().gap(px(8.)).child(line("라이브러리 미리보기",12.,600.,c.ink).line_height(px(interface::size(12.) * 1.5)))
            .child(form::copy("폴더 탭에 표시될 이름과 그룹, 순서입니다. 변경사항은 ‘적용’을 누르면 반영됩니다.",c))
            .child(canvas.mt(px(6.))).child(form::copy("항목을 누르면 해당 라이브러리를 수정할 수 있습니다.",c))
    }

    fn folder_editor_size(stack: bool) -> (f32, f32, f32) {
        let close = interface::size(24.).max(28.);
        let field = (interface::size(28.) + 2.).max(40.);
        let height = 35. + close + field + if stack { field + 8. } else { 0. };
        (close, field, height)
    }

    pub(in crate::preferences) fn folder_scroll_padding(&self) -> Pixels {
        if self.prefs.folder_inputs().is_none() { return px(0.); }
        px(Self::folder_editor_size(self.width <= 760.).2 + 32.)
    }

    fn preference_folder_editor(&self,state:&State,stack:bool,cx:&Context<Self>)->Option<(Div,f32)> {
        let c=self.c;
        let path=state.editor_path.as_ref()?.to_string_lossy().into_owned();
        let (close_height, field_height, height) = Self::folder_editor_size(stack);
        let close_button = shell::BarButton::Preference("folder-editor-close", 0);
        let (close_ink, close_bg) = self.bar_colors(close_button, false);
        let close=center().relative().bg(close_bg).w(px(28.)).h(px(close_height)).flex_none().rounded(px(4.))
            .when(self.prefs.keyboard_nav && self.prefs.focus==Focus::FolderClose,|n|n.child(visible_ring(c.accent,9.,5.)))
            .child(icon("X",18.,close_ink));
        let close = click(close,"prefs-folder-editor-close",cx,Self::dismiss_folder_editor);
        let header=row().w_full().flex_none().gap(px(6.)).child(label("경로",11.,500.,c.ink).w(px(42.)))
            .child(caption_line(path.clone(),11.,400.,c.ink,interface::size(11.)*1.5).flex_1().mr(px(6.)).id("prefs-path-tip")
                .tooltip(move|_,cx|crate::style::explanation(path.clone(),c,cx)))
            .child(title_hint(self.bar_button(close,close_button,cx),"닫기",c));
        let mut fields=if stack{col()}else{row()};
        for (i,(title,input)) in ["별칭","그룹"].into_iter().zip(state.fields.iter()).enumerate() {
            let focus=input.focus_handle(cx);
            let field=row().border_1().border_color(rgb(c.line)).rounded(px(8.)).bg(rgb(c.card))
                .track_focus(&focus).focus(move|n|n.border_color(rgb(c.accent)).shadow(vec![outline_ring(c.tint,2.)]))
                .on_mouse_down(MouseButton::Left,cx.listener(move |s,_,w,cx| {
                    if s.prefs.folder_inputs().is_some() {
                        s.prefs.focus = Focus::FolderInput(i);
                        s.prefs.keyboard_nav = false;
                        focus.focus(w,cx);
                        cx.notify();
                    }
                }))
                .gap(px(8.)).pl(px(12.)).h(px(field_height)).text_size(px(interface::size(12.)))
                .child(label(title,12.,500.,c.ink).flex_none())
                .child(TextInput::padded(input, row().flex_1().min_w_0().h_full().px(px(10.))))
                .when(stack,|n|n.flex_none().w_full()).when(!stack,|n|n.flex_1());
            fields=fields.child(field);
        }
        let inset=if self.width<=980. {14.}else{24.};
        let editor=col().absolute().left(px(inset)).right(px(inset)).bottom(px(-(height+16.)*(1.-state.editor_progress)))
            .rounded_t(px(8.)).border_1().border_b_0().border_color(rgb(c.edge))
            // GPUI takes the Gaussian sigma, half the CSS blur radius.
            .shadow(shadow(0x00000088,8.,14.)).bg(rgb(c.panel)).p(px(12.)).gap(px(10.))
            .occlude().child(header).child(fields.w_full().flex_none().gap(px(8.)))
            .when(state.active.is_none(),|n|n.child(div().absolute().inset_0().occlude()));
        Some((editor,height))
    }

    fn preference_maintenance(&self,inset:f32,stack:bool,w:&Window,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let mut card=fieldset(c,inset).gap(px(14.)).child(legend("인덱스 및 캐시 관리", c, w).mb(px(2.)))
            .child(form::immediate(c));
        for (slot,command,title,details) in [
            (2,Action::Refresh,"인덱스 색인 갱신","대상 폴더의 변경사항을 확인하고 인덱스를 최신 상태로 갱신했습니다."),
            (3,Action::Clear,"중복 매칭 캐시 초기화","저장된 중복 파일 매칭 결과 캐시를 초기화합니다."),
        ] {
            let danger=command==Action::Clear;
            let active=p.editing_folders() && !p.maintenance_busy() && (danger || !state.saved.is_empty());
            let mut item=if stack {col().items_start()}else{row()};
            item=item.w_full().flex_none().gap(px(16.)).when(danger,|n|n.mb(px(14.)))
                .child(form::copy(details,c).when(!stack,|n|n.flex_1()));
            let option=outline(c).h(px(interface::size(28.).max(36.))).px(px(12.)).gap(px(6.)).rounded(px(6.))
                .border_color(rgb(c.edge)).max_w_full()
                .when(p.keyboard_nav && p.focus==Focus::Body(slot),|n|n.relative().child(visible_ring(c.accent,11.,5.)))
                .when(danger,|n|n.child(icon("Trash2Outline",14.,c.danger)))
                .child(line(title,12.,500.,if danger {c.danger}else{c.ink}));
            item=if active {
                item.child(self.preference_action_button(p.form.mark(option, slot), ("prefs-maintenance", slot),
                    PrefAction::Folder(command), cx))
            }else{item.child(option.opacity(0.55))};
            card=card.child(item);
        }
        card
    }

    pub(in crate::preferences) fn preference_library(&self,w:&Window,cx:&Context<Self>)->(Div,Div,Option<(Div,f32)>) {
        let c=self.c;
        let p=&self.prefs;
        let state=p.folders.as_ref().unwrap();
        let inset=(self.width*0.015).clamp(14.,22.);
        let width=self.width.min(1240.)-self.preference_sidebar()-2.*self.preference_inset()-2.*inset-12.;
        let stack=width<=580. || self.preference_compact();
        let groups=order::groups(&state.rows);
        let list=self.preference_folder_list(&groups,w,cx);
        let guided=p.guiding_library();
        let columns=if guided {
            list
        } else if stack {
            let preview=self.preference_folder_preview(&groups,cx);
            col().child(list).child(preview)
        }else{
            let preview=self.preference_folder_preview(&groups,cx);
            row().items_start().child(col().w(px((width-20.)*0.6)).flex_none().child(list))
                .child(col().flex_1().child(preview))
        };
        let intro=if guided {setup_hint(c, !state.rows.is_empty(), width, w)} else {col().w_full().flex_none()
            .child(form::copy("관리할 라이브러리 대상 폴더를 추가하세요. (등록된 폴더는 중복 검사에도 사용됩니다.)",c))
            .child(form::copy("NAS나 대용량 드라이브의 폴더를 지정할 수 있습니다.",c))};
        let mut registration=fieldset(c,inset).child(legend("라이브러리 폴더 등록", c, w))
            .child(intro).child(columns.w_full().when(!guided, |n|n.gap(px(20.))).flex_none());
        if let Some(text)=state.warning.as_ref() {
            registration=registration.child(help(text.clone(),c).text_color(rgb(c.accent)));
        }
        let editor=self.preference_folder_editor(state,self.width<=760.,cx);
        let maintenance=if guided {div()} else {self.preference_maintenance(inset,stack,w,cx)};
        (registration,maintenance,editor)
    }
}
