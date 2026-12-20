//! Read the static BookManager character catalog only when the picker opens.
use super::*;
use std::sync::LazyLock;

const GROUPS:[(&str,&str);20]=[
    ("punctuation","문장 부호"),("brackets","괄호"),("math","수학"),("arrows","화살표"),
    ("currency","통화"),("symbols","기호"),("units","단위"),("letters","문자"),("numbers","숫자"),
    ("fractions","분수"),("greek","그리스"),("boxDrawing","괘선"),("fullwidthLatin","전각"),
    ("enclosedHangul","원문자"),("enclosedAlphanumeric","원숫자"),("hangul","한글"),("oldHangul","옛한글"),
    ("hiragana","히라가나"),("katakana","가타카나"),("cyrillic","키릴"),
];

const EMOJI:[(&str,&str);10]=[
    ("faces","표정"),("people","사람"),("nature","자연"),("food","음식"),("travel","여행"),
    ("objects","사물"),("activities","활동"),("hearts","하트"),("symbols","기호"),("flags","깃발"),
];

const COLUMNS:usize=14;
const PAGE:usize=COLUMNS*5;

struct Item {
    value:&'static str,
    display:&'static str,
    name:&'static str,
    categories:&'static str,
    keyword:String,
}

#[derive(Default)]
struct Catalog {
    types:[Vec<Item>;2],
    keys:HashMap<&'static str,Vec<usize>>,
}
static TABLE:LazyLock<Catalog>=LazyLock::new(||{
    let mut table=Catalog::default();
    let mut values=HashMap::new();
    for row in include_str!("../../../manuscript/characters.tsv").lines() {
        let mut parts=row.split('\t');
        let Some(kind)=parts.next() else {continue;};
        let Some(value)=parts.next() else {continue;};
        if kind=="I" {
            table.keys.insert(value,parts.filter_map(|v|values.get(v).copied()).collect());
        } else {
            let list=&mut table.types[usize::from(kind=="E")];
            if kind=="S" {values.insert(value,list.len());}
            let (Some(display),Some(name),Some(categories),Some(extra))=(parts.next(),parts.next(),parts.next(),parts.next()) else {continue;};
            list.push(Item{value,display,name,categories,keyword:format!("{value} {name} {extra}").to_lowercase()});
        }
    }
    table
});

impl Catalog {
    fn search(&self,emoji:bool,query:&str,category:&str)->Vec<usize> {
        let mut needle=query.trim().to_lowercase();
        let compact=needle.split_whitespace().collect::<String>();
        let key=compact.strip_suffix("hanja").or_else(||compact.strip_suffix("한자")).unwrap_or(&compact).trim_end_matches('+');
        let group=if emoji {None} else if category.is_empty() {self.keys.get(key)}
            else {category.strip_prefix("ime:").and_then(|v|self.keys.get(v))};
        let data=&self.types[usize::from(emoji)];
        if let Some(g)=group {
            if self.keys.get(key)==Some(g) {needle.clear();}
            return g.iter().copied().filter(|&i|data[i].keyword.contains(&needle)).collect();
        }
        data.iter().enumerate().filter(|(_,item)| (category.is_empty() || item.categories.split(',').any(|s|s==category))
            && item.keyword.contains(&needle)).map(|(i,_)|i).collect()
    }
}

pub(super) struct Picker {
    field:Entity<TextInput>,
    emoji:bool,
    category:&'static str,
    query:String,
    results:Vec<usize>,
    selected:usize,
    last:String,
}

impl Picker {
    pub fn new(cx:&mut Context<Desk>)->Self {
        let field=cx.new(|cx|TextInput::new("문자, 이름, U+코드 또는 한글 자음으로 검색",cx));
        cx.observe(&field,|s,f,cx|{
            if !matches!(s.menu,Menu::TxtSymbols(_)) {return;}
            let picker=&mut s.txt_mut().symbols;
            let query=f.read(cx).content.to_string();
            if query!=picker.query {picker.query=query;picker.search();cx.notify();}
        }).detach();
        Self{field,emoji:false,category:"",query:String::new(),results:vec![],selected:0,last:String::new()}
    }

    fn search(&mut self) {
        self.results=TABLE.search(self.emoji,&self.query,self.category);
        self.selected=0;
    }
}

impl Desk {
    pub(in crate::work::tools) fn show_symbols(&mut self,emoji:bool,w:&mut Window,cx:&mut Context<Self>) {
        self.pop(Menu::TxtSymbols(emoji),w,cx);
        let p=&mut self.txt_mut().symbols;
        p.field.update(cx,|f,cx|f.set("",w,cx));
        p.emoji=emoji;
        p.category="";
        p.query.clear();
        p.last.clear();
        p.search();
        p.field.focus_handle(cx).focus(w,cx);
    }

    fn insert_symbol(&mut self,i:usize,w:&mut Window,cx:&mut Context<Self>) {
        let p=&mut self.txt_mut().symbols;
        let Some(&n)=p.results.get(i) else {return;};
        let item=&TABLE.types[usize::from(p.emoji)][n];
        p.last=item.display.to_owned();
        p.selected=i;
        if self.work.tools.current==Tool::Writer {
            self.writer_insert_symbol(item.value,w,cx);
        } else {self.txt_insert(item.value,None,w,cx);}
    }

    pub(in crate::work::tools) fn symbol_key(&mut self,e:&KeyDownEvent,w:&mut Window,cx:&mut Context<Self>)->bool {
        let p=&mut self.txt_mut().symbols;
        let more=p.results.len().saturating_sub(1);
        if p.field.read(cx).marked_range.is_some() {return true;}
        let search=p.field.focus_handle(cx).is_focused(w);
        match e.keystroke.key.as_str() {
            "escape"=>self.close_txt_dialog(w,cx),
            "enter"=>{let i=p.selected;self.insert_symbol(i,w,cx);}
            "home" if !search=>p.selected=0,
            "end" if !search=>p.selected=more,
            "up"=>p.selected=p.selected.saturating_sub(COLUMNS),
            "down"=>p.selected=(p.selected+COLUMNS).min(more),
            "left" if !search=>p.selected=p.selected.saturating_sub(1),
            "right" if !search=>p.selected=(p.selected+1).min(more),
            "pageup"=>p.selected=p.selected.saturating_sub(PAGE),
            "pagedown"=>p.selected=(p.selected+PAGE).min(more),
            "tab"=>if search {self.focus.focus(w,cx);} else {p.field.focus_handle(cx).focus(w,cx);},
            _=>return true,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn symbol_dialog(&self,emoji:bool,cx:&Context<Self>)->Div {
        let c=self.c;
        let p=&self.txt().symbols;
        let categories=if emoji {&EMOJI[..]} else {&GROUPS[..]};
        let mut head=row().w_full().gap(px(4.)).flex_wrap();
        for (i,(key,title)) in std::iter::once(("","전체")).chain(categories.iter().copied()).enumerate() {
            head=head.child(button(toggle(p.category==key,title,c),("symbol-group",i),c,cx,move|s,_,_|{
                let p=&mut s.txt_mut().symbols;
                p.category=key;
                p.search();
            }));
        }
        let current=p.selected/PAGE;
        let total=p.results.len().div_ceil(PAGE).max(1);
        let entries=&TABLE.types[usize::from(emoji)];
        let mut grid=col().gap(px(3.)).w_full().min_h(px(215.));
        for chunk in p.results.iter().skip(current*PAGE).take(PAGE).collect::<Vec<_>>().chunks(COLUMNS).enumerate() {
            let mut line=row().gap(px(3.)).w_full();
            for (k,&&id) in chunk.1.iter().enumerate() {
                let i=current*PAGE+chunk.0*COLUMNS+k;
                let item=&entries[id];
                let target=center().h(px(40.)).flex_1().rounded(px(7.)).when(i==p.selected,|d|d.bg(rgb(c.tint)))
                    .child(label(item.display,if emoji {22.} else {18.},520.,c.ink));
                line=line.child(button(target,("symbol",i),c,cx,move|s,w,cx|s.insert_symbol(i,w,cx))
                    .tooltip(move|_,cx|cx.new(|_|Tip(item.name.into(),c)).into()));
            }
            for _ in chunk.1.len()..COLUMNS {line=line.child(grow());}
            grid=grid.child(line);
        }
        if p.results.is_empty() {grid=grid.child(hint("찾은 문자가 없습니다.",c));}
        let foot=row().w_full().gap(px(6.))
            .child(line(p.results.get(p.selected).map_or("",|&i|entries[i].name),12.,560.,c.muted).flex_1())
            .child(label(crate::interface::translated!("{}개",number(p.results.len())),12.,550.,c.muted))
            .child(button(square("ChevronLeft",c),"symbol-prev",c,cx,move|s,_,_|s.txt_mut().symbols.selected=current.saturating_sub(1)*PAGE))
            .child(label(format!("{} / {total}",current+1),12.,550.,c.muted))
            .child(button(square("ChevronRight",c),"symbol-next",c,cx,move|s,_,_|s.txt_mut().symbols.selected=(current+1).min(total-1)*PAGE));
        col().w_full().gap(px(12.)).p(px(8.))
            .child(outline(c).w_full().child(icon("Search",14.,c.muted)).child(p.field.clone()))
            .child(head).child(grid).child(foot).child(hairline(c.line))
            .child(row().w_full().gap(px(8.)).child(line(if p.last.is_empty() {crate::interface::tr("Tab 문자 선택  ·  Enter 삽입").to_string()}
                else {crate::interface::translated!("{} 삽입됨",p.last)},12.,570.,c.good).flex_1())
                .child(button(toggle(false,"닫기",c),"symbol-done",c,cx,Self::close_txt_dialog)))
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
fn catalog_has_hangul_ime_order_and_emoji_variants() {
    assert_eq!(TABLE.types[0].len(),1018);
    assert_eq!(TABLE.types[1].len(),3944);
    assert_eq!(TABLE.search(false,"ㅁ+한자",""),TABLE.keys["ㅁ"]);
    assert_eq!(TABLE.search(false,"ㄱ hanja",""),TABLE.keys["ㄱ"]);
    assert_eq!(TABLE.types[0][TABLE.search(false,"말줄임표","")[0]].value,"…");
    assert!(!TABLE.search(true,"U+1f600","").is_empty());
}
