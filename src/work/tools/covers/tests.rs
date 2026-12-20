use super::*;
use crate::shared::metadata::Draft;

fn queue(root:&Path)->Result<Queue> {
    let p=Progress::default();
    let mut q=Queue::default();
    for name in ["left/같음/1.txt","left/같음/2.txt","right/같음/1.txt","left/같음/sub/3.txt"] {
        let path=root.join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path,name)?;
        let mut f=Source::inspect(path,Tab::Tools,&p)?;
        f.meta=Some(Box::new(Draft::default()));
        q.files.push(f);
    }
    q.check_all(true);
    q.active=Some(0);
    Ok(q)
}

#[::core::prelude::v1::test]
fn similarly_named_groups_and_nested_folders_are_independent()->Result<()> {
    let tmp=tempfile::tempdir()?;
    let mut q=queue(tmp.path())?;
    let mut groups=Groups::default();
    groups.build(&q);
    assert_eq!(groups.items.len(),3);
    assert_eq!(groups.items[0].indexes,[0,1]);
    groups.closed.insert(groups.items[0].path.clone());
    groups.build(&q);
    assert_eq!(groups.rows.len(),5);
    assert_eq!(groups.positions[&0],0);
    q.toggle(0);
    let path=q.files[0].path.clone();
    groups.remove(&mut q,0);
    assert_eq!(q.files.len(),2);
    assert_eq!(q.checked,2);
    assert!(path.exists());
    assert_eq!(groups.items.len(),2);
    assert_ne!(Scope::for_book(&path,true),Scope::for_book(&q.files[0].path,true));
    assert_ne!(Scope::for_book(&path,true),Scope::for_book(&path,false));
    Ok(())
}
