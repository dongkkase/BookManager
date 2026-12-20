//! A blank-line pass keeps links, TTS and audio boundaries. Structure that the
//! editor cannot recreate by typing (cells, headings and code) is left intact.
use super::*;

fn space(n:&Node)->bool {
    !n.marks.iter().any(|m|matches!(m.kind.as_str(),"link"|"code"|"tts"|"audioRange"))
        && (n.kind=="hardBreak" || n.kind=="text" && n.text.trim_matches(|c:char|c.is_whitespace() || c=='\u{feff}').is_empty())
}

fn clean(root:&Arc<Node>,protected:&HashSet<&str>,removed:&mut usize)->Arc<Node> {
    let removable=|n:&Arc<Node>|n.kind=="paragraph" && !protected.contains(n.attr("id")) && n.content.iter().all(|v|space(v));
    if root.content.is_empty() {return root.clone();}
    let count=*removed;
    let mut items=vec![];
    match root.kind.as_str() {
        "paragraph"=>{
            if protected.contains(root.attr("id")) && root.content.iter().all(|n|space(n)) {return root.clone();}
            for row in root.content.split_inclusive(|ch|ch.kind=="hardBreak") {
                if row.iter().all(|n|space(n)) {*removed+=1;}
                else {items.extend(row.iter().cloned());}
            }
        }
        "doc"|"blockquote"|"column"|"columns"|"bulletList"|"orderedList"|"listItem"=>{
            let keep=root.content.iter().find(|v|!removable(v)).is_none_or(|n|root.kind=="listItem" && n.kind!="paragraph");
            for (i,n) in root.content.iter().enumerate() {
                if !(i==0 && keep) && removable(n) {*removed+=1;}
                else {items.push(clean(n,protected,removed));}
            }
        }
        _=>{}
    }
    if *removed==count {return root.clone();}
    let mut next=root.clone();
    Arc::make_mut(&mut next).content=items;
    next
}

pub(crate) struct Plan {
    pub revision:u64,
    pub selected:usize,
    pub all:bool,
    pub removed:usize,
    pub chapters:Vec<(usize,Arc<Node>)>,
}

pub(crate) fn inspect(p:&Project,i:usize,all:bool,stop:&impl Fn()->bool)->Result<Plan> {
    let mut linked:HashMap<&str,HashSet<&str>>=HashMap::new();
    fn scan<'a>(n:&'a Node,linked:&mut HashMap<&'a str,HashSet<&'a str>>) {
        for m in &n.marks {
            if m.kind=="link" && let Some((dest,id))=m.attrs["href"].as_str().and_then(|s|s.strip_prefix("epub:")).and_then(|s|s.split_once('#')) {
                linked.entry(dest).or_default().insert(id);
            }
        }
        for child in &n.content {scan(child,linked);}
    }
    for ch in &p.chapters {check(stop)?;scan(&ch.content,&mut linked);}
    let mut plan=Plan{revision:p.revision,selected:i,all,removed:0,chapters:vec![]};
    let empty=HashSet::new();
    for (j,ch) in p.chapters.iter().enumerate() {
        if !all && i!=j {continue;}
        check(stop)?;
        let new=clean(&ch.content,linked.get(ch.id.as_str()).unwrap_or(&empty),&mut plan.removed);
        if !Arc::ptr_eq(&new,&ch.content) {
            let mut chapter=ch.as_ref().clone();
            chapter.content=new.clone();
            chapter.validate()?;
            plan.chapters.push((j,new));
        }
    }
    Ok(plan)
}

#[cfg(test)]
#[test]
fn protect_structural_spaces_marked_breaks_and_inbound_links()->Result<()> {
    let mut p=Project::new("essay","ko");
    let mut dest=Node::paragraph("");
    Arc::make_mut(&mut dest).attrs=json!({"id":"dest"});
    let br=||Node::leaf("hardBreak",Value::Null);
    let line=Node::group("paragraph",Value::Null,vec![
        Node::run("별",vec![Mark::new("bold",Value::Null)]),br(),Node::run("\t ",vec![]),br(),Node::run("달",vec![])]);
    let quote=Node::group("blockquote",Value::Null,vec![Node::paragraph(""),Node::paragraph("")]);
    let node=Node::group("table",Value::Null,vec![Node::group("tableRow",Value::Null,
        vec![Node::group("tableCell",Value::Null,vec![Node::paragraph(""),Node::paragraph("")])])]);
    let code=Node::group("codeBlock",Value::Null,vec![Node::run("\t ",vec![])]);
    let list=Node::group("bulletList",Value::Null,vec![Node::group("listItem",Value::Null,
        vec![Node::paragraph(""),quote.clone()])]);
    let id=p.chapters[0].id.clone();
    Arc::make_mut(&mut p.chapters[0]).content=Node::doc(vec![node.clone(),line,dest,list,quote,code.clone(),Node::paragraph("")]);
    Arc::make_mut(&mut p.chapters[1]).content=Node::doc(vec![Node::group("paragraph",Value::Null,vec![
        Node::run("link",vec![Mark::new("link",json!({"href":format!("epub:{id}#dest")}))])]),Node::paragraph("")]);
    let one=inspect(&p,0,false,&||false)?;
    assert_eq!((one.removed,one.chapters.len()),(4,1));
    let out=&one.chapters[0].1;
    assert_eq!(&out.content[0],&node);
    assert_eq!(out.content[1].flatten(),"별\n달");
    assert_eq!(out.content[1].content[0].marks[0].kind,"bold");
    assert_eq!(out.content[2].attr("id"),"dest");
    assert_eq!(&out.content[5],&code);
    let all=inspect(&p,0,true,&||false)?;
    assert_eq!((all.removed,all.chapters.len()),(5,2));
    Ok(())
}
