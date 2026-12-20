//! Display changes keep the original pixels. A pixel edit registers a new
//! asset and updates just the selected occurrence.
use super::*;

pub(crate) enum Change {
    Width(f64,bool),
    Unit(bool),
    Align(&'static str),
    Wrap(&'static str),
    Caption(String),
    Alt(String),
    Decorative(bool),
    Replace(String),
}

pub(crate) fn pixels(n:&Node,width:f64)->f64 {
    let value=n.attrs["width"].as_f64().unwrap_or(100.);
    if n.attr("widthUnit")=="px" {value.min(width)} else {value*width/100.}
}

fn resize(n:&mut Node,value:f64,px:bool,paper:f64)->Result<()> {
    let max=if px {8192.} else {100.};
    ensure!((1.0..=max).contains(&value),"너비는 1~{max} 사이로 입력하세요.");
    let max=if matches!(n.attr("textWrap"),"left"|"right") {if px {(paper*0.5).floor().clamp(1.,max)} else {50.}} else {max};
    n.attrs["width"]=json!(value.round().clamp(1.,max) as u64);
    n.attrs["widthUnit"]=json!(if px {"px"} else {"%"});
    Ok(())
}

pub(crate) fn apply(root:&mut Arc<Node>,path:&[usize],paper:f64,change:Change)->Result<()> {
    ensure!(paper.is_finite() && paper>0.,"본문 폭을 확인하세요.");
    let n=Node::edit(root,path)?;
    ensure!(n.kind=="image","선택한 위치에 이미지가 없습니다.");
    match change {
        Change::Width(value,px)=>resize(n,value,px,paper)?,
        Change::Unit(px)=>{
            let old=pixels(n,paper);
            resize(n,if px {old} else {old*100./paper}.max(1.),px,paper)?;
        }
        Change::Align(align)=>{
            ensure!(matches!(align,"left"|"center"|"right"),"그림 정렬을 확인하세요.");
            n.attrs["align"]=json!(align);
            n.attrs["textWrap"]=json!("none");
        }
        Change::Wrap(side)=>{
            ensure!(matches!(side,"left"|"right"),"글이 흐를 방향을 확인하세요.");
            let value=n.attrs["width"].as_f64().unwrap_or(100.);
            let px=n.attr("widthUnit")=="px";
            n.attrs["textWrap"]=json!(side);
            resize(n,value,px,paper)?;
        }
        Change::Caption(text)=>n.attrs["caption"]=json!(text),
        Change::Alt(text)=>n.attrs["alt"]=json!(text),
        Change::Decorative(value)=>n.attrs["decorative"]=json!(value),
        Change::Replace(id)=>n.attrs["assetId"]=json!(id),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_unit_and_wrapping_only_touch_one_instance()->Result<()> {
        let source=Node::leaf("image",json!({"assetId":"a_i","align":"center","width":80,"alt":"설명"}));
        let mut root=Node::doc(vec![source.clone(),source.clone()]);
        let mut edit=|op|->Result<_> {
            apply(&mut root,&[1],640.,op)?;
            Ok(root.content[1].clone())
        };
        assert_eq!(edit(Change::Unit(true))?.attrs["width"],512);
        assert_eq!(edit(Change::Wrap("left"))?.attrs["width"],320);
        assert_eq!(edit(Change::Unit(false))?.attrs["width"],50);
        assert_eq!(edit(Change::Align("center"))?.attrs["textWrap"],"none");
        assert!(edit(Change::Width(8193.,true)).is_err());
        assert!(edit(Change::Width(101.,false)).is_err());
        assert_eq!(edit(Change::Caption("그림".into()))?.attr("alt"),"설명");
        assert_eq!(edit(Change::Replace("a_new".into()))?.attr("caption"),"그림");
        assert_eq!(root.content[0],source);
        Ok(())
    }
}
