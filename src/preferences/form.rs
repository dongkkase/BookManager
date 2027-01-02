//! Groups can span more than one viewport. Track the individual controls so
//! keyboard focus reveals the right row even when the helper text wraps.
use super::*;
use crate::style::SwitchEffect;
use std::{cell::{Cell,RefCell},rc::Rc};

type Marker=Rc<Cell<Option<Bounds<Pixels>>>>;
type Rows=Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>;

#[derive(Default)]
pub(super) struct Layout {
    rows:Rows,
    order:RefCell<Vec<PrefAction>>,
    pub(super) tracks:[Marker;2],
    pub(super) terms:[ScrollHandle;3],
    switches:RefCell<Vec<(PrefAction,SwitchEffect)>>,
    choices:Rows,
    pub(super) licenses:RefCell<notices::Typeset>,
}

impl Layout {
    // Providers and license lists contain many controls. Resolve the current
    // tab order once for the whole render, including newly enabled actions.
    pub(super) fn prepare(&self,order:Vec<PrefAction>) {
        *self.order.borrow_mut()=order;
    }

    pub(super) fn slot(&self,action:PrefAction)->Option<usize> {
        self.order.borrow().iter().position(|v|*v==action)
    }

    pub(super) fn at(&self,index:usize)->Option<PrefAction> {
        self.order.borrow().get(index).copied()
    }

    pub(super) fn bounds(&self,i:usize)->Option<Bounds<Pixels>> {
        self.rows.borrow().get(i).copied().flatten()
    }

    pub(super) fn choice_bounds(&self,i:usize)->Option<Bounds<Pixels>> {
        self.choices.borrow().get(i).copied().flatten()
    }

    pub(super) fn control_bounds(&self, i: usize) -> Option<Bounds<Pixels>> {
        match self.at(i) {
            Some(PrefAction::Show(_)) => self.choice_bounds(i),
            Some(PrefAction::Quality) => self.tracks[Slider::Quality as usize].get(),
            Some(PrefAction::Threads) => self.tracks[Slider::Threads as usize].get(),
            _ => None,
        }.or_else(|| self.bounds(i))
    }

    pub(super) fn mark(&self,node:Div,i:usize)->Div {
        Self::track(node,i,self.rows.clone())
    }

    fn track(node:Div,i:usize,rows:Rows)->Div {
        node.relative().child(canvas(move|bounds,_,_|{
            let mut slots=rows.borrow_mut();
            if slots.len()<=i {slots.resize(i+1,None);}
            slots[i]=Some(bounds);
        },|_,_,_,_|{}).absolute().inset_0())
    }
}

pub(super) fn focus_ring(c: Colors, focused: bool) -> Vec<BoxShadow> {
    if focused { vec![outline_ring(c.accent, 5.), outline_ring(c.card, 3.)] } else { Vec::new() }
}

pub(super) fn fieldset(c:Colors,inset:f32)->Div {
    // Keep the total inline padding when GPUI snaps each edge separately.
    let right=inset.round();
    let left=(inset*2.).round()-right;
    card(c).w_full().py(px(inset)).pl(px(left)).pr(px(right)).rounded(px(13.)).gap(px(16.))
}

pub(super) fn notice(text:impl crate::interface::Caption,c:Colors)->Div {
    row().w_full().flex_none().items_start().gap(px(8.)).px(px(14.)).py(px(12.))
        .rounded(px(6.)).border_1().border_color(rgb(c.line)).bg(rgb(c.soft))
        .child(icon("Info",16.,c.ink).mt(px(interface::size(11.) * 0.15))).child(copy(text,c).flex_1().text_color(rgb(c.ink)))
}

pub(super) fn immediate(c:Colors)->Div {
    notice("이 영역의 관리 작업은 하단의 ‘적용’ 버튼과 별개로 실행됩니다.",c)
}

// The settings help text inherits the workspace's letter spacing. Its actual
// width depends on the adjacent switch, icon or scrollbar, even within one page.
#[derive(Clone, Copy, PartialEq)]
enum CaptionLayout {
    Plain,
    Legend,
    Preview,
    Provider(usize),
    WithIcon,
}

impl CaptionLayout {
    fn indent(self, line: usize) -> Pixels {
        // The inline icon occupies 18px plus a 7px gap on the first line.
        if self == Self::WithIcon && line == 0 { px(25.) } else { px(0.) }
    }
}

struct Description(SharedString, CaptionLayout);

impl Description {
    fn lines(text: &str, face: Lettering, width: Pixels, layout: CaptionLayout, font: &Font, w: &Window) -> Vec<ShapedLine> {
        if layout == CaptionLayout::Preview {
            return face.wrap_with_font(text, width, None, font.clone(), w);
        }
        text.split_terminator('\n').enumerate().flat_map(|(index, part)| {
            if part.trim().is_empty() {
                vec![face.shape(" ", w)]
            } else {
                face.settings_lines(part, width, layout.indent(index), w)
            }
        }).collect()
    }
}

impl Element for Description {
    type RequestLayoutState = (Lettering, Pixels);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        w: &mut Window, _: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let style = w.text_style();
        let step = style.line_height.to_pixels(style.font_size, w.rem_size());
        let size_px = f32::from(style.font_size.to_pixels(w.rem_size()));
        let face = Lettering {
            size: size_px, weight: style.font_weight.0,
            spacing: if self.1 == CaptionLayout::Legend { -0.015 } else { -0.018 * interface::size(13.) / size_px },
            ink: u32::from(Rgba::from(style.color)) >> 8,
        };
        let text = self.0.clone();
        let mode = self.1;
        let font = style.font();
        let key = (text.clone(), font.clone(), face.size, face.spacing, step, interface::current(), mode, w.scale_factor());
        let layout = w.request_keyed_measured_layout(Style::default(), key, move |known, space, w, _| {
            let width = known.width.unwrap_or_else(|| match space.width {
                AvailableSpace::Definite(value) => value,
                AvailableSpace::MaxContent => px(f32::MAX),
                AvailableSpace::MinContent => px(0.),
            });
            if width <= px(0.) { return size(px(0.), step); }
            let lines = Self::lines(&text, face, width, mode, &font, w);
            let measured = lines.iter().enumerate().map(|(index, line)| line.width + mode.indent(index)).max().unwrap_or_default();
            // Round the block once, keeping adjacent provider rows on the
            // same text grid. Ceil on each caption accumulates down the form.
            let mut edge = if let CaptionLayout::Provider(row) = mode {
                f32::from(step) * row as f32
            } else { 0. };
            let height = px(crate::style::snapped_height(&mut edge, f32::from(step) * lines.len() as f32, w.scale_factor()));
            size(known.width.unwrap_or(measured.ceil().min(width)), height)
        });
        (layout, (face, step))
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        _: Bounds<Pixels>, _: &mut Self::RequestLayoutState, _: &mut Window, _: &mut App) {}

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>, state: &mut Self::RequestLayoutState, _: &mut (), w: &mut Window, cx: &mut App) {
        if bounds.size.width <= px(0.) || !bounds.intersects(&w.content_mask().bounds) { return; }
        let (face, step) = *state;
        let style = w.text_style();
        let mut origin = bounds.origin;
        for (index, line) in Self::lines(&self.0, face, bounds.size.width, self.1, &style.font(), w).into_iter().enumerate() {
            let start = origin + point(self.1.indent(index), px(0.));
            let _ = line.paint(start, step, TextAlign::Left, None, w, cx);
            if let Some(mut underline) = style.underline {
                underline.color.get_or_insert(style.color);
                let baseline = (step + line.ascent - line.descent) * 0.5;
                w.paint_underline(start + point(px(0.), baseline + px(3.)), line.width, &underline);
            }
            origin.y += step;
        }
    }
}

pub(super) fn copy(text:impl crate::interface::Caption,c:Colors)->Div {
    description(text,c,CaptionLayout::Plain)
}

pub(super) fn field_label(text: impl crate::interface::Caption, c: Colors) -> Div {
    let size = interface::size(12.);
    copy(text, c).text_size(px(size)).font(interface::ui_font(500.)).text_color(rgb(c.ink))
        .line_height(px(leading(size, 1.5)))
}

pub(super) fn preview(family: &str, scale: u16, c: Colors, cx: &App) -> Div {
    let size = (13. * scale as f32 / 100.).round().max(8.);
    description("가나다 ABC 123 · 편안한 책 관리", c, CaptionLayout::Preview)
        .font(interface::preview(family, cx)).text_size(px(size))
        .line_height(px(leading(size, 1.65))).text_color(rgb(c.ink))
}

pub(super) fn icon_copy(name:&'static str,text:&'static str,c:Colors)->Div {
    let offset = (interface::size(11.) * 1.65 - 18.) * 0.5;
    description(text,c,CaptionLayout::WithIcon).relative().min_h(px(20.))
        .child(icon(name,18.,c.muted).absolute().left_0().top(px(offset + 1.)))
}

pub(super) fn provider_description(text:&'static str,c:Colors,position:usize)->Div {
    description(text,c,CaptionLayout::Provider(position)).line_height(px(crate::style::leading(interface::size(11.),1.6)))
}

fn description(text:impl crate::interface::Caption,c:Colors,mode:CaptionLayout)->Div {
    div().min_w_0().max_w_full().whitespace_normal()
        .text_size(px(interface::size(11.))).line_height(px(interface::size(11.) * 1.65))
        .font(interface::ui_font(400.)).text_color(rgb(c.muted)).child(Description(text.caption(), mode))
}

impl Desk {
    // GPUI suppresses hover after keyboard input. In the settings panel the
    // button under a stationary pointer remains hovered after Escape or Tab.
    pub(crate) fn preference_pointer_button(&self, w: &Window) -> Option<shell::BarButton> {
        let p = &self.prefs;
        if !matches!(p.page, 4 | 5) || !p.opened || !p.ready || p.selected.is_some() || p.question.is_some()
            || p.speech.confirm.is_some() || p.search.as_ref().is_some_and(services::State::active) { return None; }
        let point = w.mouse_position();
        if !p.scroll.bounds().contains(&point) { return None; }
        p.form.order.borrow().iter().enumerate().find_map(|(i, action)| {
            let name = match action {
                PrefAction::Service(services::Action::Help(_)) => "provider-help",
                PrefAction::Reveal(_) | PrefAction::Erase(_) => "secret",
                _ => return None,
            };
            p.form.bounds(i)?.contains(&point).then_some(shell::BarButton::Preference(name,i))
        })
    }

    pub(super) fn preference_toggle(&self,action:PrefAction,on:bool)->Div {
        let mut switches=self.prefs.form.switches.borrow_mut();
        let effect=if let Some((_,effect))=switches.iter().find(|(entry,_)|*entry==action) {
            effect.clone()
        }else{
            let effect=SwitchEffect::new(on);
            switches.push((action,effect.clone()));
            effect
        };
        let p=&self.prefs;
        let focused=p.keyboard_nav && matches!(p.focus,Focus::Body(i) if p.form.at(i)==Some(action));
        effect.sized(self.c, on, 40., interface::size(24.).max(24.), false).rounded_full()
            .when(focused, |n| n.child(visible_ring(self.c.accent, 25., 5.)))
    }

    pub(super) fn form_page(&self)->Div {
        col().w_full().flex_none().gap(px(18.))
    }

    pub(super) fn form_group(&self,title:&'static str)->Div {
        fieldset(self.c,(self.width*0.015).clamp(14.,22.)).gap(px(12.))
            .child(description(title, self.c, CaptionLayout::Legend).text_color(rgb(self.c.ink))
                .font(interface::ui_font(interface::list_weight(700.))).text_size(px(interface::size(13.)))
                .line_height(px(interface::size(13.) * 1.5)).mb(px(4.)))
    }

    pub(super) fn form_field(&self,field:Div,action:PrefAction,border:bool)->Div {
        let p=&self.prefs;
        let index=p.form.slot(action);
        let current = index.is_some_and(|i| p.focus == Focus::Body(i));
        let focused = current && p.keyboard_nav;
        let focus_within = current && action != PrefAction::Data && (p.keyboard_nav ||
            matches!(action, PrefAction::Quality | PrefAction::Threads | PrefAction::Show(_)));
        let field=field.flex_none().border_1().rounded(px(8.)).border_color(
            if focus_within {rgb(self.c.accent)}else if border {rgb(self.c.line)}else {rgba(0)})
            .when(border && focus_within,|n|n.bg(rgb(self.c.card)).shadow(vec![outline_ring(self.c.tint,2.)]))
            .when(focused && action == PrefAction::Data, |n| n.shadow(focus_ring(self.c, true)));
        if let Some(i)=index {p.form.mark(field,i)}else{field}
    }

    pub(super) fn preference_action_button(&self, node: Div, id: (&'static str, usize),
        action: PrefAction, cx: &Context<Self>) -> Stateful<Div> {
        let c = self.c;
        let key = shell::BarButton::Preference(id.0, id.1);
        let hover = match action {
            PrefAction::Association(associations::Action::Apply)
            | PrefAction::Speech(speech::Action::Install)
            | PrefAction::Folder(library::Action::Add) => None,
            PrefAction::Folder(library::Action::Clear)
            | PrefAction::Service(services::Action::Clear) => Some(mix(c.card, c.danger, 0.11)),
            _ => Some(c.hover),
        };
        let node = node.when_some(hover, |node, color| {
            node.bg(rgb(mix(c.card, color, self.bar_hover.amount(key))))
        });
        let button = click(node, id, cx, move |s, w, cx| {
            s.prefs.keyboard_nav &= s.prefs.focus == Focus::Body(id.1);
            s.preference_action(action, 1, w, cx);
        });
        if hover.is_some() { self.bar_button(button, key, cx) } else { button }
    }

    pub(super) fn form_button(&self,node:Div,action:PrefAction,cx:&Context<Self>)->Div {
        let Some(i)=self.prefs.form.slot(action) else {return node.opacity(0.55);};
        if matches!(action, PrefAction::Speech(_) | PrefAction::Service(services::Action::Clear)) {
            return col().flex_none().child(self.preference_action_button(node, ("prefs-row", i), action, cx));
        }
        let button=click(node,("prefs-row",i),cx,move|s,w,cx|{
            s.prefs.keyboard_nav &= s.prefs.focus == Focus::Body(i);
            s.preference_action(action,1,w,cx);
        });
        let button=if matches!(action,PrefAction::Library|PrefAction::AuthorLookup|PrefAction::Notice(_)) {
            let c=self.c;
            button.hover(move|n|n.bg(rgb(c.hover)))
        }else{button};
        col().flex_none().child(button)
    }

    pub(super) fn form_select(&self,list:List,title:&'static str,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let action=PrefAction::Show(list);
        let selected = p.index(list);
        let text=list.display(selected, p.titles(list)[selected]);
        let name = list.uploads().filter(|(_, first)| selected >= *first).map(|_| text.clone());
        let title = if matches!(list, List::Language | List::Font | List::Scale | List::Sound | List::Loading | List::Format | List::Compression) {
            format!("{} :", interface::tr(title))
        } else { interface::tr(title).to_owned() };
        let height = (interface::size(12.) * 1.5).ceil() + 16.;
        let control=row().flex_1().min_w_0().min_h(px(height.max(38.))).pr(px(2.)).gap(px(7.))
            .child(Lettering::workspace(12., 400., c.ink)
                .aligned(text, leading(interface::size(12.), 1.5), TextAlign::Right).flex_1())
            .child(icon("ChevronDown",15.,c.ink))
            .when(list==List::Sound && !p.draft.archive.play_sound,|n|n.opacity(0.55));
        let caption = field_label(title, c).max_w(relative(0.40)).py(px(6.));
        let node = row().min_h(px((height + 2.).max(40.))).pl(px(12.)).gap(px(8.));
        let Some(index) = p.form.slot(action).filter(|_| list != List::Sound || p.draft.archive.play_sound) else {
            return self.form_field(node.child(caption).child(control), action, true);
        };
        // The select opens on mouse down. Its associated label dispatches a
        // click on release, so dragging away from a label must not open it.
        let activate = move |s: &mut Desk, w: &mut Window, cx: &mut Context<Desk>| {
            s.prefs.keyboard_nav = false;
            s.preference_action(action, 1, w, cx);
        };
        let caption = click(caption, ("prefs-label", index), cx, activate);
        let control = Layout::track(control, index, p.form.choices.clone()).id(("prefs-row", index))
            .cursor_pointer().on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                activate(s, w, cx);
                cx.notify();
            }));
        let control = if let Some(name) = name { title_hint(control, name, c) } else { control };
        self.form_field(node.child(caption).child(control), action, true)
    }

    pub(super) fn form_switch(&self,action:PrefAction,on:bool,title:&'static str,description:impl crate::interface::Caption,cx:&Context<Self>)->Div {
        let c=self.c;
        let description=description.caption();
        let words = col().flex_1().gap(px(4.))
            .child(field_label(title, c))
            .when(!description.is_empty(), |n| n.child(copy(description,c).line_height(px(interface::size(11.) * 1.6))));
        let toggle = self.preference_toggle(action, on);
        let index = self.prefs.form.slot(action);
        // Browser keyboard navigation reveals the switch, even when its description wraps.
        let toggle = if let Some(i) = index { self.prefs.form.mark(toggle, i) } else { toggle.cursor(CursorStyle::OperationNotAllowed) };
        let node = row().gap(px(10.)).min_h(px(24.)).child(words).child(toggle);
        let node = node.when(action == PrefAction::Detail, |n| {
            n.ml(px(16.)).pl(px(16.)).border_l_2().border_color(rgb(c.edge))
        });
        self.form_button(node, action, cx)
    }
}
