//! The EPUB shortcut re-enters the Tools workspace. Keep persisted tab IDs
//! and drag destinations independent from the number of controls we draw.
use super::*;
use tools::Tool;

#[derive(Clone, Copy)]
enum EntryPoint {
    Tab(usize, Tab),
    Writer,
}

impl EntryPoint {
    fn title(self)->&'static str {
        match self {
            Self::Writer=>Tool::Writer.title(),
            Self::Tab(_,Tab::Organizer)=>"압축 파일 구조 정리(평탄화)",
            Self::Tab(_,Tab::Metadata)=>"메타데이터 관리",
            Self::Tab(_,t)=>t.name(),
        }
    }

    fn short(self)->&'static str {
        match self {
            Self::Writer=>"EPUB",
            Self::Tab(_,Tab::Organizer)=>"평탄화",
            Self::Tab(_,Tab::Renamer)=>"내부 이름",
            Self::Tab(_,Tab::Metadata)=>"정보",
            Self::Tab(_,Tab::Tools)=>"도구",
            Self::Tab(_,Tab::Sharing)=>"공유",
            _=>self.title(),
        }
    }

    fn symbol(self)->&'static str {
        match self {
            Self::Writer=>"BookOpenText",
            Self::Tab(_,t)=>t.icon(),
        }
    }

    fn selected(self,tab:Tab,writer:bool)->bool {
        match self {
            Self::Writer=>writer,
            Self::Tab(_,t)=>!writer && tab==t,
        }
    }
}

fn entries()->impl Iterator<Item=EntryPoint> {
    ORDER.into_iter().enumerate().filter(|(_,t)|t.available()).flat_map(|(i,t)|{
        std::iter::once(EntryPoint::Tab(i,t)).chain((t==Tab::Tools).then_some(EntryPoint::Writer))
    })
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    brand: f32,
    menu: bool,
    full: bool,
    short: bool,
    active: bool,
    open: bool,
    labels_only: bool,
    inset: f32,
}

fn brand_width(width: f32, sidebar: f32, em: f32) -> f32 {
    let inner = width - 2. * 18.;
    if inner <= 512. + 49. * em {
        92.
    } else if inner <= 680. + 51. * em || sidebar == 0. {
        207.
    } else {
        26. + (sidebar - 29.).clamp(182., 222.)
    }
}

fn fit(width: f32, brand: f32, menu: f32, labels: [f32; 3], count: usize, open: f32) -> Layout {
    // Keep the active tab visible while the others switch from text and
    // symbols to text only, then to symbols only. Reserve all native actions.
    let free = width - (8. * 30. + 7. * 3. + 18.) - 6.;
    let icons = count as f32 * 27.;
    let brand = brand.min(free - icons).max(0.);
    let room = (free - brand - icons).max(0.);
    let [long, brief, selected] = labels;
    let menu = if brand > 92. && room >= menu + selected { menu } else { 0. };
    let strip = free - brand - menu;
    let em = 12.5 * interface::scale();
    let (compact, text) = if interface::current() == interface::language("ja") {
        (165. + 49. * em, 272. + 50. * em)
    } else {
        (180. + 40. * em, 311. + 43. * em)
    };
    let preferred = strip > compact;
    let labels_only = preferred && strip <= text;
    let saved = if labels_only { count.saturating_sub(1) as f32 * 20. } else { 0. };
    let budget = room - menu + saved;
    let full = preferred && budget >= long;
    let short = preferred && !full && budget >= brief;
    let active = !full && !short && room - menu >= selected;
    let labels_only = labels_only && (full || short);
    let inset = if !full && !short && room - menu >= selected + count as f32 * 10. { 10. } else { 5. };
    Layout {
        brand, menu: menu > 0., full, short, active, labels_only, inset,
        open: full && !labels_only && budget - long >= open,
    }
}

impl Desk {
    pub(super) fn launch_writer_shortcut(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.menu!=Menu::None || self.work_busy() || self.saving_catalog || self.pending || self.find.index.busy(){return;}
        self.open_tool(Tool::Writer,Vec::new(),w,cx);
    }

    pub(crate) fn work_tabs(&self,w:&Window,cx:&Context<Self>)->(Div,f32,bool) {
        let c=self.c;
        let writer=self.work.tab==Tab::Tools && self.work.tools.current==Tool::Writer;
        let selected=|e:EntryPoint|e.selected(self.work.tab,writer);
        let mut widths=[0.;3];
        let mut count=0;
        for e in entries(){
            let weight=if selected(e){680.}else{560.};
            let long=caption_width(w,e.title(),12.5,weight);
            let short=if e.title()==e.short(){long}else{caption_width(w,e.short(),12.5,weight)};
            widths[0]+=long+12.;
            widths[1]+=short+6.;
            if selected(e){widths[2]=short+6.;}
            count+=1;
        }
        let brand = brand_width(self.width, self.left(), interface::size(13.));
        let layout=fit(self.width,brand,
            19.+caption_width(w,"전체 메뉴",12.,620.),widths,count,46.+caption_width(w,"책 열기",12.,620.));
        let mut tabs=row().h_full().flex_1().min_w_0().gap(px(if layout.full {8.} else {2.})).overflow_hidden();
        for e in entries(){
            let active=selected(e);
            let ink=if active {c.accent} else {c.muted};
            let title=if layout.full {e.title()}else{e.short()};
            let show=layout.full || layout.short || layout.active && active;
            let item=row().relative().gap(px(5.)).px(px(layout.inset)).flex_none().h_full()
                .when(active || !layout.labels_only, |n| n.child(icon(e.symbol(),15.,ink)))
                .when(matches!(e,EntryPoint::Tab(_,Tab::Releases)) && self.unread_releases(),|n|
                    n.child(dot(6.,c.accent).absolute().top(px(12.)).right(px(1.))))
                .when(show,|el|el.child(label(title,12.5,if active {680.}else{560.},ink)))
                .when(active,|el|el.child(div().absolute().bottom_0().left(px(4.)).right(px(4.)).h(px(2.)).bg(rgb(c.accent))));
            let node=match e {
                EntryPoint::Tab(i,tab)=>self.tab_target(item,tab,i,cx),
                EntryPoint::Writer=>button(item,"launch-writer",c,cx,Self::launch_writer_shortcut),
            };
            tabs=tabs.child(if show && title==e.title() {node} else {explain(node,e.title(),c)});
        }
        if layout.open {
            tabs=tabs.child(button(chip("BookOpen","책 열기",c),"open-book",c,cx,Self::pick_book));
        }
        (tabs,layout.brand,layout.menu)
    }
}

#[cfg(test)]
mod tests {
    use super::{EntryPoint,Tab,ORDER,entries,fit};

    #[test]
    fn shortcut_has_no_persistent_or_drag_slot() {
        let order=entries().filter_map(|e|if let EntryPoint::Tab(i,t)=e {Some((i,t))}else{None}).collect::<Vec<_>>();
        assert_eq!(order,ORDER.into_iter().enumerate().filter(|(_,t)|t.available()).collect::<Vec<_>>());
        assert_eq!(entries().filter(|e|e.selected(Tab::Tools,true)).count(),1);
        assert_eq!(entries().filter(|e|e.selected(Tab::Tools,false)).count(),1);
        assert_eq!(Tab::resolve("tools",Some(5)),Tab::Tools);
        assert_eq!(Tab::resolve("",Some(4)),Tab::Sharing);
        assert_eq!(Tab::resolve("5",None),Tab::Releases);
    }

    #[test]
    fn header_tracks_the_visible_strip_and_the_effective_font_size() {
        for (width, brand, menu, text, compact) in [
            (1440., 221., true, false, false),
            (1280., 207., true, true, false),
            (1200., 207., true, false, true),
            (1120., 92., false, true, false),
            (864., 92., false, false, true),
        ] {
            let wanted = super::brand_width(width, 224., 13.);
            assert_eq!(wanted, brand);
            let layout = fit(width, wanted, 67., [500., 246., 30.], 8, 97.);
            assert_eq!((layout.menu, layout.labels_only, layout.active), (menu, text, compact));
        }
        assert_eq!(super::brand_width(1440., 520., 13.), 248.);
        assert_eq!(super::brand_width(1280., 224., 17.), 92.);
        assert_eq!(super::brand_width(1920., 0., 13.), 207.);
    }

    #[test]
    fn all_buttons_fit_even_at_minimum_size_with_wide_sidebar() {
        for width in [790.,862.,980.,1040.,1200.,1440.,1600.,1920.] {
            for scale in [0.8,1.,1.25,1.55] {
                for text in [[495.,278.,76.],[624.,357.,92.],[659.,366.,95.]] {
                    let labels=text.map(|x|x*scale);
                    let menu=20.+80.*scale;
                    let open=46.+80.*scale;
                    let layout=fit(width,width*0.4,menu,labels,8,open);
                    let mut actual=279.+layout.brand+8.*(17.+layout.inset*2.);
                    if layout.labels_only {actual-=7.*20.;}
                    assert!(layout.brand>=205.);
                    if layout.menu {actual+=menu;}
                    if layout.open {actual+=open;}
                    if layout.full {actual+=labels[0];}
                    if layout.short {actual+=labels[1];}
                    if layout.active {actual+=labels[2];}
                    assert!(actual<=width,"{layout:?} {actual} > {width}");
                }
            }
        }
    }
}
