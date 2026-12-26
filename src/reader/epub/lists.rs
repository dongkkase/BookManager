//! XHTML list defaults, including mixed ordered and unordered descendants.
use ego_tree::NodeId;
use scraper::ElementRef;
use std::collections::HashMap;

pub(super) type Numbers=HashMap<NodeId,i32>;

pub(super) fn numbers(body:ElementRef<'_>)->Numbers {
    let mut values=Numbers::new();
    // Walk a list only once. Looking behind every item is quadratic for large tables of contents.
    for list in body.descendent_elements().filter(|e|matches!(e.value().name(),"ol"|"ul"|"menu")) {
        let items=||list.child_elements().filter(|n|n.value().name()=="li");
        let reverse=list.attr("reversed").is_some();
        let mut current=list.attr("start").and_then(|n|n.trim().parse::<i32>().ok())
            .unwrap_or_else(||if reverse {items().count().min(i32::MAX as usize) as i32}else{1});
        for item in items() {
            if let Some(n)=item.attr("value").and_then(|n|n.trim().parse().ok()) {current=n;}
            values.insert(item.id(),current);
            current=current.saturating_add(if reverse {-1}else{1});
        }
    }
    values
}

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub(super) enum Marker {
    #[default]
    Disc,
    None,Circle,Square,Decimal,Padded,Latin(bool),Roman(bool),
}

impl Marker {
    pub(super) fn html(self,attr:&str)->Self {
        match attr {
            "1"=>Self::Decimal,"a"=>Self::Latin(false),"A"=>Self::Latin(true),
            "i"=>Self::Roman(false),"I"=>Self::Roman(true),
            _=>self.css(attr),
        }
    }

    pub(super) fn css(self,raw:&str)->Self {
        raw.split_ascii_whitespace().find_map(|s|Some(match s {
            "none"=>Self::None,"disc"=>Self::Disc,"circle"=>Self::Circle,"square"=>Self::Square,
            "decimal"=>Self::Decimal,"decimal-leading-zero"=>Self::Padded,
            "lower-alpha"|"lower-latin"=>Self::Latin(false),"upper-alpha"|"upper-latin"=>Self::Latin(true),
            "lower-roman"=>Self::Roman(false),"upper-roman"=>Self::Roman(true),_=>return None,
        })).unwrap_or(self)
    }

    pub(super) fn label(self,mut n:i32)->String {
        let mut text=String::new();
        match self {
            Self::None=>return text,
            Self::Disc=>return "•  ".into(),
            Self::Circle=>return "◦  ".into(),
            Self::Square=>return "▪  ".into(),
            Self::Padded if (-9..=9).contains(&n)=>{
                if n<0 {text.push('-');}
                text.push('0');
                text.push_str(&n.abs().to_string());
            }
            Self::Latin(upper) if n>0=>{
                while n>0 {
                    n-=1;
                    text.insert(0,char::from(if upper {b'A'}else{b'a'}+(n%26) as u8));
                    n/=26;
                }
            }
            Self::Roman(upper) if (1..4000).contains(&n)=>{
                for (value,part) in [(1000,"M"),(900,"CM"),(500,"D"),(400,"CD"),(100,"C"),(90,"XC"),
                    (50,"L"),(40,"XL"),(10,"X"),(9,"IX"),(5,"V"),(4,"IV"),(1,"I")] {
                    while n>=value {text.push_str(part);n-=value;}
                }
                if !upper {text.make_ascii_lowercase();}
            }
            _=>text=n.to_string(),
        }
        text.push_str(". ");
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversed_numbering_is_independent_in_nested_lists() {
        let html=scraper::Html::parse_document("<ol reversed><li>a<ol start='27'><li>b</li></ol></li><li value='6'>x<li>y</ol>");
        let nums=numbers(html.root_element());
        let values=html.root_element().descendent_elements().filter_map(|e|nums.get(&e.id()).copied()).collect::<Vec<_>>();
        assert_eq!(values,[3,27,6,5]);
        assert_eq!(Marker::Latin(true).label(values[1]),"AA. ");
        assert_eq!(Marker::Roman(false).label(944),"cmxliv. ");
        assert_eq!(Marker::Roman(true).label(0),"0. ");
        assert_eq!(Marker::Padded.label(-1),"-01. ");
        assert_eq!(Marker::Decimal.css("none outside").label(1),"");
    }
}
