//! Settings read from a private copy of legacy2 Local Storage. New display
//! preferences belong to the GPUI workspace and do not open Chromium for writing.
use super::*;

pub(crate) const COUNT:&str="bookmanager.folderSidebar.libraryVisibleCount";
pub(crate) const FIELDS:&str="bookmanager.folderSidebar.libraryDisplayFields";
pub(crate) const COLLAPSED:&str="bookmanager.folderSidebar.collapsedSections";
const LIMITS:[usize;5]=[5,8,12,20,0];

#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq,Debug)]
#[serde(default)]
pub(crate) struct Libraries {
    pub count:usize,
    pub info:[bool;3],
}

impl Default for Libraries {
    fn default()->Self {Self{count:5,info:[true;3]}}
}

impl Libraries {
    pub(crate) fn imported(count:Value,fields:Value)->Self {
        let n=count.as_u64().or_else(||count.as_str()?.parse().ok())
            .and_then(|i|usize::try_from(i).ok()).unwrap_or(5);
        Self {
            count:if LIMITS.contains(&n) {n} else {5},
            info:["folders","files","updatedAt"].map(|key|fields[key]!=false),
        }
    }

    fn limit(&self)->usize {
        if self.count==0 {usize::MAX} else if LIMITS.contains(&self.count) {self.count} else {5}
    }

    pub(crate) fn height(&self)->f32 {
        if self.info.contains(&true) {interface::row_height(interface::row_height(39.))}
        else {interface::row_height(28.)}
    }

    pub(crate) fn max_height(&self,lib:&Library)->f32 {
        let mut last="";
        let mut height=0.;
        for &id in lib.roots.iter().take(self.limit()) {
            let group=&lib.folders[id].group;
            if group!=last {height+=22.;last=group;}
            height+=self.height();
        }
        height
    }
}

pub(crate) fn sections(value:Value)->[bool;3] {
    ["reading","libraries","folders"].map(|name|value[name]!=true)
}

impl Desk {
    pub(crate) fn library_display(&self)->Libraries {
        self.workspace.library_display.unwrap_or(self.lib.library_display)
    }

    pub(crate) fn update_library_display(&mut self,i:usize,cx:&mut Context<Self>) {
        let mut settings=self.library_display();
        if let Some(&count)=LIMITS.get(i) {settings.count=count;}
        else if let Some(value)=settings.info.get_mut(i-LIMITS.len()) {*value= !*value;}
        else {return;}
        self.workspace.library_display=Some(settings);
        self.workspace.changed=true;
        self.libs_scroll.set_offset(point(px(0.),px(0.)));
        cx.notify();
    }

    pub(crate) fn display_options(&self,cx:&Context<Self>)->Div {
        let settings=self.library_display();
        let c=self.c;
        let mut body=col().gap(px(2.)).w_full();
        let fields=["하위 폴더 수","파일 수","업데이트 일시"];
        for i in 0..LIMITS.len()+fields.len() {
            if i==LIMITS.len() {
                body=body.child(hairline(c.line).my(px(4.))).child(label("표시 정보",11.5,660.,c.muted).ml(px(8.)));
            }
            let (text,on)=if let Some(&count)=LIMITS.get(i) {
                (if count==0 {interface::tr("모두 표시").to_owned()} else {interface::translated!("{}개 표시",number(count))},settings.count==count)
            } else {
                let field=i-LIMITS.len();
                (interface::tr(fields[field]).to_owned(),settings.info[field])
            };
            let option=row().w_full().h(px(interface::row_height(32.))).flex_none().px(px(8.)).gap(px(8.)).rounded(c.round(6.))
                .when(on,|v|v.bg(rgb(c.tint)))
                .child(icon(if on {"Check"} else {"Minus"},14.,if on {c.accent} else {c.edge}))
                .child(line(text,12.5,if on {650.} else {540.},if on {c.accent} else {c.ink}));
            body=body.child(button(option,("library-option",i),c,cx,move|s,_,cx|s.update_library_display(i,cx)));
            keyboard::checked(on);
        }
        body
    }
}
