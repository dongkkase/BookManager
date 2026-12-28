use super::*;
use std::sync::OnceLock;

pub fn all()->&'static [(&'static str,&'static str)] {
    static LIST:OnceLock<Vec<(&str,&str)>>=OnceLock::new();
    LIST.get_or_init(||{
        let mut entries=vec![
            ("BookManager · MIT License",include_str!("../../LICENSE")),
            ("GPUI",include_str!("../../assets/GPUI-LICENSE.txt")),
            ("Lucide",include_str!("../../assets/Lucide-LICENSE.txt")),
            ("Noto Sans KR",include_str!("../../assets/NotoSansKR-OFL.txt")),
            ("뷰어 글꼴 · SIL Open Font License",include_str!("../../assets/ViewerFonts-OFL.txt")),
            ("Unicode",include_str!("../../assets/UNICODE-LICENSE.txt")),
        ];
        for (intro,doc) in [("구성 요소",include_str!("../../THIRD_PARTY_NOTICES.md")),
            ("기존 앱의 고지",include_str!("../../backup/legacy2/THIRD_PARTY_NOTICES.md"))] {
            let mut sections=doc.split("\n## ");
            if let Some(first)=sections.next().map(str::trim).filter(|s|s.lines().count()>1){entries.push((intro,first));}
            for entry in sections {
                if let Some((title,text))=entry.split_once('\n'){entries.push((title.trim(),text.trim()));}
            }
        }
        entries
    })
}

impl Desk {
    pub(super) fn preference_licenses(&self,cx:&Context<Self>)->Div {
        let c = self.c;
        let entries = all();
        let mut lines = entries[0].1.lines();
        let name = lines.next().unwrap_or("MIT License");
        let copyright = lines.find(|line|line.starts_with("Copyright")).unwrap_or_default();
        let badge = row().flex_none().gap(px(6.)).rounded(px(6.)).py(px(5.)).px(px(9.))
            .bg(rgb(c.soft)).border_1().border_color(rgb(c.edge))
            .child(icon("FileCheck",17.,c.accent)).child(label(name,12.,600.,c.accent));
        let app = self.form_group("BookManager")
            .child(row().flex_wrap().gap(px(10.)).child(badge).child(form::copy(copyright.to_owned(),c)))
            .child(form::copy("BookManager는 MIT 라이선스로 제공됩니다.",c).my(px(2.)))
            .child(self.license_notice(0,"라이선스 원문 보기",cx));
        let mut third = self.form_group("서드파티 고지").gap(px(8.))
            .child(form::copy("사용된 라이브러리와 데이터의 저작권 및 라이선스 고지입니다. 항목을 펼쳐 원문을 확인할 수 있습니다.",c).mt(px(4.)).mb(px(6.)));
        for (i,(title,_)) in entries.iter().enumerate().skip(1) {
            third=third.child(self.license_notice(i,title,cx));
        }
        self.form_page().child(app).child(third)
    }

    fn license_notice(&self,index:usize,title:&'static str,cx:&Context<Self>)->Div {
        let c = self.c;
        let open = self.prefs.expanded.contains(&index);
        let action = PrefAction::Notice(index);
        let focused = self.prefs.keyboard_nav && self.prefs.focus == Focus::Body(index);
        let size = interface::size(8.);
        let marker = canvas(|_,_,_|(), move |bounds,_,w,_| {
            let mut shape = PathBuilder::fill();
            let vertices = if open { [(0.,0.1),(1.,0.1),(0.5,1.)] }else{ [(0.,0.),(0.86,0.5),(0.,1.)] };
            let [a,b,d] = vertices.map(|(x,y)|bounds.origin + point(px(size*x), px(size*y)));
            shape.move_to(a);
            shape.line_to(b);
            shape.line_to(d);
            shape.close();
            if let Ok(path) = shape.build() {w.paint_path(path,rgb(c.ink));}
        }).size(px(size)).flex_none();
        let trigger = row().relative().w_full().rounded(px(5.)).gap(px(interface::size(5.))).px(px(12.)).py(px(11.))
            .when(focused,|n|n.child(keyboard_ring(c,9.,4.)))
            .child(marker).child(label(title,12.,400.,c.ink).min_w_0().whitespace_normal().flex_1()
                .line_height(px(interface::size(18.))));
        let heading = self.form_button(self.prefs.form.mark(trigger,index),action,cx);
        let mut card = col().w_full().flex_none().rounded(px(6.)).border_1()
            .bg(rgb(c.card)).border_color(rgb(c.line)).child(heading);
        if open {
            let mut body = col().w_full().flex_none().p(px(14.)).gap(px(interface::size(18.15)))
                .border_t_1().border_color(rgb(c.line));
            for (n,paragraph) in all()[index].1.trim().split("\n\n").enumerate() {
                let line=div().w_full().flex_none().text_color(rgb(c.ink))
                    .font_family(if cfg!(target_os="macos"){"Menlo"}else{"Consolas"})
                    .text_size(px(interface::size(11.))).line_height(px(interface::size(18.15)));
                body=body.child(self.selectable(line,Passage::Notice(index),n,paragraph,cx));
            }
            card=card.child(body);
        }
        card
    }

    pub(super) fn copy_notice(&mut self,index:usize,cx:&mut Context<Self>) {
        if self.prefs.page!=7 || !self.prefs.expanded.contains(&index) {return;}
        if !self.automated {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(all()[index].1.to_owned()));
            self.message(interface::tr("원문을 복사했습니다."),cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn includes_current_and_archived_acknowledgments() {
        let list=super::all();
        assert!(list[0].1.contains("Permission is hereby granted"));
        assert!(list.iter().any(|row|row.0=="Cargo 패키지"));
        assert!(list.iter().any(|row|row.0=="CSS Tree"));
        assert!(list.iter().all(|row|!row.1.is_empty()));
    }
}
