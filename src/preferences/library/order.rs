//! The sidebar groups folders by first occurrence, even if the saved rows
//! are interleaved. Do not rewrite their order for a no-op drop.
use super::Registration;
use std::collections::HashMap;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Slot {
    Heading(usize),
    Entry(usize),
    Ungrouped,
}

pub(super) struct Group {
    pub name:String,
    pub rows:Vec<usize>,
}

pub(super) fn groups(rows:&[Registration])->Vec<Group> {
    let mut result=Vec::new();
    let mut indexes=HashMap::new();
    for (i,row) in rows.iter().enumerate() {
        let group=*indexes.entry(&row.group).or_insert_with(||{
            result.push(Group{name:row.group.clone(),rows:Vec::new()});
            result.len()-1
        });
        result[group].rows.push(i);
    }
    result
}

pub(super) fn adjacent(rows:&[Registration],from:usize,whole:bool,down:bool)->Option<Slot>{
    let groups=groups(rows);
    let ordered:Vec<_>=groups.iter().flat_map(|g|g.rows.iter().copied()).collect();
    let index=ordered.iter().position(|&i|i==from)?;
    let valid=|&&i:&&usize|!whole || rows[i].group!=rows[from].group;
    let to=if down {ordered[index+1..].iter().find(valid)}else{ordered[..index].iter().rev().find(valid)};
    to.copied().map(Slot::Entry)
}

pub(super) fn move_to(rows:&mut Vec<Registration>,from:usize,whole:bool,slot:Slot,after:bool)->Option<usize>{
    let source=&rows.get(from)?.group;
    let mut groups=groups(rows);
    let initial:Vec<_>=groups.iter().flat_map(|g|g.rows.iter().copied()).collect();
    let a=groups.iter().position(|g|&g.name==source)?;
    let name=match slot {
        Slot::Heading(i)|Slot::Entry(i)=>&rows.get(i)?.group,
        Slot::Ungrouped if whole=>return None,
        Slot::Ungrouped=>"",
    };
    let changed=source!=name;
    let mut b=groups.iter().position(|g|g.name==name).unwrap_or_else(||{
        groups.push(Group{name:String::new(),rows:Vec::new()});
        groups.len()-1
    });
    if whole {
        if !changed {return None;}
        let group=groups.remove(a);
        if a<b {b-=1;}
        groups.insert(b+usize::from(after),group);
    }else{
        if slot==Slot::Entry(from) {return None;}
        groups[a].rows.retain(|&i|i!=from);
        let target=&mut groups[b].rows;
        let index=if let Slot::Entry(i)=slot {
            target.iter().position(|&n|n==i)?+usize::from(after)
        }else{target.len()};
        target.insert(index,from);
    }
    let order:Vec<_>=groups.iter().flat_map(|g|g.rows.iter().copied()).collect();
    if order==initial && (whole || !changed) {return None;}
    let selected=order.iter().position(|&i|i==from)?;
    if !whole && changed {rows[from].group=name.to_owned();}
    *rows=order.into_iter().map(|i|rows[i].clone()).collect();
    Some(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample()->Vec<Registration>{
        ["A","B","A","C","B"].into_iter().enumerate().map(|(i,group)|{
            Registration{path:i.to_string().into(),alias:i.to_string(),group:group.into()}
        }).collect()
    }

    fn order(rows:&[Registration])->String {
        rows.iter().map(|r|r.alias.as_str()).collect()
    }

    #[test]
    fn group_moves_keep_first_seen_order_and_internal_order(){
        let mut rows=sample();
        assert_eq!(adjacent(&rows,1,true,false),Some(Slot::Entry(2)));
        assert_eq!(move_to(&mut rows,1,true,Slot::Entry(2),true),None);
        assert_eq!(order(&rows),"01234");
        assert_eq!(move_to(&mut rows,1,true,Slot::Heading(0),false),Some(0));
        assert_eq!(order(&rows),"14023");
        assert_eq!(move_to(&mut rows,3,true,Slot::Entry(4),true),Some(4));
        assert_eq!(order(&rows),"14302");
        assert_eq!(adjacent(&rows,4,true,true),None);
    }

    #[test]
    fn folder_moves_match_the_visible_list_and_allow_an_empty_group(){
        let mut rows=sample();
        assert_eq!(adjacent(&rows,0,false,true),Some(Slot::Entry(2)));
        assert_eq!(move_to(&mut rows,0,false,Slot::Entry(2),true),Some(1));
        assert_eq!(order(&rows),"20143");
        assert_eq!(move_to(&mut rows,1,false,Slot::Entry(2),false),Some(1));
        assert_eq!(rows[1].group,"B");
        assert_eq!(move_to(&mut rows,1,false,Slot::Heading(3),false),Some(3));
        assert_eq!(order(&rows),"21403");
        assert_eq!(move_to(&mut rows,3,false,Slot::Ungrouped,true),Some(4));
        assert_eq!(order(&rows),"21430");
        assert!(rows[4].group.is_empty());
        assert_eq!(move_to(&mut rows,0,false,Slot::Entry(99),false),None);
        assert_eq!(move_to(&mut rows,9,true,Slot::Heading(3),true),None);
        assert_eq!(move_to(&mut rows,0,true,Slot::Ungrouped,true),None);
        assert_eq!(order(&rows),"21430");
    }
}
