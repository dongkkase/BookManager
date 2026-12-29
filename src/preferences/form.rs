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
    card(c).w_full().p(px(inset)).rounded(px(13.)).gap(px(16.))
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
struct Description(SharedString);

impl Description {
    fn lines(text: &str, face: Lettering, width: Pixels, w: &Window) -> Vec<ShapedLine> {
        text.split_terminator('\n').flat_map(|part| {
            if part.trim().is_empty() {
                vec![face.shape(" ", w)]
            } else {
                face.normal_lines(part, width, None, w)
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
            size: size_px, weight: 400., spacing: -0.018 * interface::size(13.) / size_px,
            ink: u32::from(Rgba::from(style.color)) >> 8,
        };
        let text = self.0.clone();
        let key = (text.clone(), style.font(), face.size, face.spacing, step);
        let layout = w.request_keyed_measured_layout(Style::default(), key, move |known, space, w, _| {
            let width = known.width.unwrap_or_else(|| match space.width {
                AvailableSpace::Definite(value) => value,
                AvailableSpace::MaxContent => px(f32::MAX),
                AvailableSpace::MinContent => px(0.),
            });
            if width <= px(0.) { return size(px(0.), step); }
            let lines = Self::lines(&text, face, width, w);
            let measured = lines.iter().map(|line| line.width).max().unwrap_or_default();
            size(known.width.unwrap_or(measured.ceil().min(width)), step * lines.len() as f32)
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
        for line in Self::lines(&self.0, face, bounds.size.width, w) {
            let _ = line.paint(origin, step, TextAlign::Left, None, w, cx);
            if let Some(mut underline) = style.underline {
                underline.color.get_or_insert(style.color);
                let baseline = (step + line.ascent - line.descent) * 0.5;
                w.paint_underline(origin + point(px(0.), baseline + px(3.)), line.width, &underline);
            }
            origin.y += step;
        }
    }
}

pub(super) fn copy(text:impl crate::interface::Caption,c:Colors)->Div {
    div().min_w_0().max_w_full().whitespace_normal()
        .text_size(px(interface::size(11.))).line_height(px(interface::size(11.) * 1.65))
        .font(interface::ui_font(400.)).text_color(rgb(c.muted)).child(Description(text.caption()))
}

impl Desk {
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
            .when(focused, |n| n.child(keyboard_ring(self.c, 25., 5.)))
    }

    pub(super) fn form_page(&self)->Div {
        col().w_full().flex_none().gap(px(18.))
    }

    pub(super) fn form_group(&self,title:&'static str)->Div {
        fieldset(self.c,(self.width*0.015).clamp(14.,22.)).gap(px(12.))
            .child(label(title,13.,700.,self.c.ink).line_height(px(interface::size(13.) * 1.5)).whitespace_normal().mb(px(4.)))
    }

    pub(super) fn form_field(&self,field:Div,action:PrefAction,border:bool)->Div {
        let p=&self.prefs;
        let index=p.form.slot(action);
        let focused=p.keyboard_nav && index.is_some_and(|i|p.focus==Focus::Body(i));
        let focus_within = focused && action != PrefAction::Data;
        let field=field.flex_none().border_1().rounded(px(8.)).border_color(
            if focus_within {rgb(self.c.accent)}else if border {rgb(self.c.line)}else {rgba(0)})
            .when(border && focus_within,|n|n.bg(rgb(self.c.card)).shadow(vec![outline_ring(self.c.tint,2.)]))
            .when(focused && action == PrefAction::Data, |n| n.shadow(focus_ring(self.c, true)));
        if let Some(i)=index {p.form.mark(field,i)}else{field}
    }

    pub(super) fn form_button(&self,node:Div,action:PrefAction,cx:&Context<Self>)->Div {
        let Some(i)=self.prefs.form.slot(action) else {return node.opacity(0.55);};
        let button=click(node,("prefs-row",i),cx,move|s,w,cx|{
            s.prefs.keyboard_nav=false;
            s.preference_action(action,1,w,cx);
        });
        let button=if matches!(action,PrefAction::Library|PrefAction::AuthorLookup|PrefAction::Notice(_)|PrefAction::Speech(_)
            |PrefAction::Service(services::Action::Help(_)|services::Action::Clear)) {
            let c=self.c;
            button.hover(move|n|n.bg(rgb(c.hover)))
        }else{button};
        col().flex_none().child(button)
    }

    pub(super) fn form_select(&self,list:List,title:&'static str,cx:&Context<Self>)->Div {
        let p=&self.prefs;
        let c=self.c;
        let action=PrefAction::Show(list);
        let text=view::choice_name(list,p.titles(list)[p.index(list)]);
        let title = if matches!(list, List::Language | List::Font | List::Scale | List::Sound | List::Format | List::Compression) {
            format!("{} :", interface::tr(title))
        } else { interface::tr(title).to_owned() };
        let height = (interface::size(12.) * 1.5).ceil() + 16.;
        let mut control=row().flex_1().min_w_0().min_h(px(height.max(38.))).pr(px(2.)).gap(px(7.))
            .child(line(text,12.,400.,c.ink).flex_1().text_right()).child(icon("ChevronDown",15.,c.ink))
            .when(list==List::Sound && !p.draft.archive.play_sound,|n|n.opacity(0.55));
        if let Some(index)=p.form.slot(action) {
            control=Layout::track(control,index,p.form.choices.clone());
        }
        let node=row().min_h(px((height + 2.).max(40.))).pl(px(12.)).gap(px(8.))
            .child(label(title,12.,500.,c.ink).whitespace_normal().max_w(relative(0.54))).child(control);
        let field=self.form_field(node,action,true);
        if list==List::Sound && !p.draft.archive.play_sound {field}else{self.form_button(field,action,cx)}
    }

    pub(super) fn form_switch(&self,action:PrefAction,on:bool,title:&'static str,description:impl crate::interface::Caption,cx:&Context<Self>)->Div {
        let c=self.c;
        let description=description.caption();
        let words = col().flex_1().gap(px(4.))
            .child(label(title,12.,500.,c.ink).line_height(px(interface::size(12.) * 1.5)).whitespace_normal())
            .when(!description.is_empty(), |n| n.child(copy(description,c).line_height(px(interface::size(11.) * 1.6))));
        let toggle = self.preference_toggle(action, on);
        let index = self.prefs.form.slot(action);
        // Browser keyboard navigation reveals the switch, even when its description wraps.
        let toggle = if let Some(i) = index { self.prefs.form.mark(toggle, i) } else { toggle };
        let node = row().gap(px(10.)).min_h(px(24.)).child(words).child(toggle);
        if index.is_none() { return node.opacity(0.55); }
        let button = self.form_button(node, action, cx);
        if action==PrefAction::Detail {
            col().flex_none().ml(px(16.)).pl(px(16.)).border_l_2().border_color(rgb(c.edge)).child(button)
        }else{button}
    }
}
