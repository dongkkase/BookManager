//! Local checkboxes can reveal parts of an EPUB. Bind only labels that
//! reference a checkbox in this section. There is no form submission.
use ego_tree::NodeId;
use scraper::{ElementRef,Html,Node};
use std::collections::{HashMap,HashSet};

#[derive(Clone,Copy,Debug)]
pub struct Toggle {
    pub id:u64,
    pub checked:bool,
}

pub(super) type Labels=HashMap<NodeId,Toggle>;

pub(super) fn prepare(section:usize,html:&mut Html,changed:&HashSet<u64>)->Labels {
    let mut inputs=HashMap::new();
    let mut count=0;
    for node in html.tree.values_mut() {
        let Node::Element(input)=node else {continue;};
        if input.name()!="input" || !input.attr("type").is_some_and(|v|v.eq_ignore_ascii_case("checkbox"))
            || input.attr("disabled").is_some() {continue;}
        let Some(key)=input.attr("id").filter(|s|!s.is_empty() && s.len()<=512).map(str::to_owned) else {continue;};
        let id=(section as u64)<<32|count;
        count+=1;
        if count>2048 {break;}
        let mut checked=input.attr("checked").is_some();
        if changed.contains(&id) {
            checked = !checked;
            if checked {
                if let Some((mut name,_))=input.attrs.first().cloned() {
                    name.local="checked".into();
                    input.attrs.push((name,"checked".into()));
                    input.attrs.sort_unstable_by(|a,b|a.0.cmp(&b.0));
                }
            } else {
                input.attrs.retain(|(name,_)|name.local.as_ref()!="checked");
            }
        }
        inputs.entry(key).or_insert(Toggle{id,checked});
    }
    if inputs.is_empty() {return Labels::default();}
    html.tree.nodes().filter_map(ElementRef::wrap).filter(|el|el.value().name()=="label")
        .filter_map(|el|Some((el.id(),*inputs.get(el.attr("for")?)?))).collect()
}
